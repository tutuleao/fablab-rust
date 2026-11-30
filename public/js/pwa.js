/* Instalação na tela inicial (Android/iOS) e notificações do administrador. */
(function () {
  'use strict';

  const DISMISS_KEY = 'fablab:install-dismissed-at';
  const DISMISS_DAYS = 14;
  let installEvent = null;
  let swRegistration = null;

  const isStandalone = () =>
    window.matchMedia('(display-mode: standalone)').matches || navigator.standalone === true;

  const isIos = () =>
    /iPad|iPhone|iPod/.test(navigator.userAgent) ||
    (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1);

  const isAndroid = () => /Android/i.test(navigator.userAgent);

  function dismissedRecently() {
    const at = Number(localStorage.getItem(DISMISS_KEY) || 0);
    return at && Date.now() - at < DISMISS_DAYS * 24 * 60 * 60 * 1000;
  }

  /* ------------------------------- Notificações ------------------------------ */

  function permission() {
    return 'Notification' in window ? Notification.permission : 'unsupported';
  }

  async function enableNotifications() {
    if (!('Notification' in window)) return 'unsupported';
    if (Notification.permission === 'granted') return 'granted';
    if (Notification.permission === 'denied') return 'denied';

    try {
      const result = await Notification.requestPermission();
      if (result === 'granted') {
        await notify('Avisos do Fab Lab ligados', {
          body: 'Você vai receber reservas e envios de alunos aqui neste aparelho.',
          tag: 'fablab-boas-vindas'
        });
      }
      return result;
    } catch {
      return 'denied';
    }
  }

  // Mostra a notificação pelo service worker (funciona com a aba em segundo
  // plano); cai para a API direta em navegadores sem service worker.
  async function notify(title, options = {}) {
    if (permission() !== 'granted') return false;

    const data = { url: options.url || location.pathname, ...(options.data || {}) };
    const payload = {
      body: options.body || '',
      tag: options.tag || 'fablab',
      renotify: Boolean(options.tag),
      icon: '/img/icon-192.png',
      badge: '/img/favicon-32.png',
      lang: 'pt-BR',
      data,
      silent: options.silent === true
    };

    try {
      const registration = swRegistration || (await navigator.serviceWorker.ready);
      await registration.showNotification(title, payload);
      return true;
    } catch {
      try {
        new Notification(title, payload); // eslint-disable-line no-new
        return true;
      } catch {
        return false;
      }
    }
  }

  function notifyButton() {
    const menu = document.querySelector('.user-menu');
    if (!menu || document.getElementById('admin-notify-toggle')) return null;

    const button = document.createElement('button');
    button.type = 'button';
    button.id = 'admin-notify-toggle';
    button.className = 'btn btn-ghost btn-sm notify-toggle';
    button.setAttribute('aria-label', 'Avisos do navegador');
    button.innerHTML =
      '<span class="notify-dot" aria-hidden="true"></span><span id="admin-notify-label">Ativar avisos</span>';

    const sound = menu.querySelector('#admin-sound-toggle');
    menu.insertBefore(button, sound || menu.firstChild);

    const label = button.querySelector('#admin-notify-label');

    function paint() {
      const state = permission();
      const on = state === 'granted';
      button.classList.toggle('is-on', on);
      button.setAttribute('aria-pressed', String(on));
      button.title = on
        ? 'Avisos do navegador ligados neste aparelho'
        : state === 'denied'
          ? 'Avisos bloqueados nas permissões do navegador'
          : 'Receber reservas e envios como notificação do sistema';
      label.textContent = on ? 'Avisos ligados' : state === 'denied' ? 'Avisos bloqueados' : 'Ativar avisos';
    }

    button.addEventListener('click', async () => {
      const result = await enableNotifications();
      paint();
      if (result === 'denied') {
        FabLab.toast('Libere as notificações nas permissões do navegador para este site.', 'error');
      } else if (result === 'granted') {
        FabLab.toast('Avisos do navegador ligados.');
      }
    });

    paint();
    return { button, paint };
  }

  // No painel do administrador: pede a permissão assim que houver um toque
  // (o Safari só aceita o pedido a partir de um gesto do usuário).
  function startAdminNotifications() {
    if (!location.pathname.startsWith('/admin')) return;
    const control = notifyButton();

    const ask = async () => {
      if (permission() === 'default') await enableNotifications();
      if (control) control.paint();
    };

    if (permission() === 'granted') return;

    document.addEventListener('pointerdown', ask, { once: true, passive: true });
    setTimeout(() => {
      if (permission() === 'default') ask();
    }, 2500);
  }

  /* -------------------------------- Instalação ------------------------------- */

  function sheet() {
    let dialog = document.getElementById('install-sheet');
    if (dialog) return dialog;

    dialog = document.createElement('dialog');
    dialog.id = 'install-sheet';
    dialog.className = 'install-sheet';
    dialog.innerHTML = `
      <div class="install-sheet-card">
        <div class="install-sheet-head">
          <strong>Colocar o Fab Lab na tela inicial</strong>
          <button type="button" class="icon-btn" data-install-close aria-label="Fechar">×</button>
        </div>
        <p class="install-sheet-lead">O app abre em tela cheia, com o ícone da Rede Fab Lab.</p>
        <ol class="install-steps" data-ios>
          <li>Toque em <strong>Compartilhar</strong> na barra do Safari.</li>
          <li>Escolha <strong>Adicionar à Tela de Início</strong>.</li>
          <li>Confirme em <strong>Adicionar</strong>.</li>
        </ol>
        <ol class="install-steps" data-android hidden>
          <li>Toque no menu <strong>⋮</strong> do Chrome.</li>
          <li>Escolha <strong>Instalar aplicativo</strong> ou <strong>Adicionar à tela inicial</strong>.</li>
          <li>Confirme em <strong>Instalar</strong>.</li>
        </ol>
        <button type="button" class="btn btn-primary btn-block" data-install-close>Entendi</button>
      </div>
    `;
    document.body.appendChild(dialog);

    dialog.addEventListener('click', (event) => {
      if (event.target === dialog || event.target.closest('[data-install-close]')) dialog.close();
    });

    dialog.querySelector('[data-ios]').hidden = !isIos();
    dialog.querySelector('[data-android]').hidden = isIos();
    return dialog;
  }

  function installButton() {
    if (isStandalone() || dismissedRecently()) return;
    if (document.querySelector('.install-cta')) return;

    const button = document.createElement('button');
    button.type = 'button';
    button.className = 'install-cta';
    button.innerHTML =
      '<span class="install-cta-icon" aria-hidden="true"></span><span>Instalar app</span>';

    const close = document.createElement('button');
    close.type = 'button';
    close.className = 'install-cta-close';
    close.setAttribute('aria-label', 'Não mostrar agora');
    close.textContent = '×';
    close.addEventListener('click', (event) => {
      event.stopPropagation();
      localStorage.setItem(DISMISS_KEY, String(Date.now()));
      button.remove();
    });

    button.appendChild(close);

    button.addEventListener('click', async () => {
      if (installEvent) {
        installEvent.prompt();
        const choice = await installEvent.userChoice;
        if (choice.outcome === 'accepted') {
          localStorage.setItem(DISMISS_KEY, String(Date.now()));
          button.remove();
        }
        installEvent = null;
        return;
      }
      sheet().showModal();
    });

    document.body.appendChild(button);
  }

  /* --------------------------------- Início --------------------------------- */

  function register() {
    if (!('serviceWorker' in navigator)) return;
    navigator.serviceWorker
      .register('/sw.js', { scope: '/' })
      .then((registration) => {
        swRegistration = registration;
      })
      .catch(() => {
        /* sem service worker: instalação e notificações seguem sem a casca offline */
      });
  }

  window.addEventListener('beforeinstallprompt', (event) => {
    event.preventDefault();
    installEvent = event;
    installButton();
  });

  window.addEventListener('appinstalled', () => {
    localStorage.setItem(DISMISS_KEY, String(Date.now()));
    const button = document.querySelector('.install-cta');
    if (button) button.remove();
  });

  window.FabLabPwa = {
    isStandalone,
    isIos,
    isAndroid,
    permission,
    enableNotifications,
    notify,
    promptInstall: () => sheet().showModal()
  };

  register();
  startAdminNotifications();

  // iOS não dispara beforeinstallprompt: mostra o atalho depois da primeira
  // interação, para não cobrir a tela de login sem o usuário ter visto nada.
  if (isIos() && !isStandalone() && !dismissedRecently()) {
    document.addEventListener(
      'pointerdown',
      () => setTimeout(installButton, 800),
      { once: true, passive: true }
    );
  }
})();
