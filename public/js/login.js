'use strict';

(() => {
  const form = document.getElementById('login-form');
  const username = document.getElementById('username');
  const password = document.getElementById('password');
  const errorBox = document.getElementById('login-error');
  const submit = document.getElementById('login-submit');
  const toggle = document.getElementById('toggle-password');

  let showingPassword = false;

  toggle.addEventListener('click', () => {
    showingPassword = !showingPassword;
    password.type = showingPassword ? 'text' : 'password';
    toggle.textContent = showingPassword ? 'Ocultar' : 'Mostrar';
    toggle.setAttribute('aria-label', showingPassword ? 'Ocultar senha' : 'Mostrar senha');
  });

  // Quem já tem sessão vai direto para a área certa.
  FabLab.api('/api/session')
    .then((data) => {
      if (!data || !data.user) return;
      window.location.replace(
        data.user.role === 'admin'
          ? '/admin/dashboard'
          : data.user.role === 'student'
            ? '/projetos'
            : '/app'
      );
    })
    .catch(() => {});

  form.addEventListener('submit', async (event) => {
    event.preventDefault();
    FabLab.showFormError(errorBox, '');

    const user = username.value.trim();
    const pass = String(password.value);

    if (!user || !pass) {
      FabLab.showFormError(errorBox, 'Informe usuário e senha.');
      return;
    }

    FabLab.setButtonLoading(submit, true, 'Entrando...');

    try {
      // Uma única rota para todos; o papel decide o redirecionamento.
      const data = await FabLab.api('/api/login', {
        method: 'POST',
        body: { username: user, password: pass }
      });

      const destination =
        data.redirect || (data.user && data.user.role === 'admin' ? '/admin/dashboard' : '/app');
      window.location.href = destination;
    } catch (error) {
      FabLab.setButtonLoading(submit, false);
      FabLab.showFormError(errorBox, error.message || 'Usuário ou senha inválidos.');
      password.focus();
      password.select();
    }
  });

  /* ------------------------- Cadastro de aluno ------------------------- */

  const registerModal = document.getElementById('student-register-modal');
  const registerForm = document.getElementById('student-register-form');
  const registerError = document.getElementById('student-register-error');
  const registerSubmit = document.getElementById('student-register-submit');
  const openRegister = document.getElementById('open-student-register');

  if (registerModal && registerForm) {
    FabLab.wireDialogClose(registerModal);

    openRegister.addEventListener('click', () => {
      registerForm.reset();
      FabLab.showFormError(registerError, '');
      FabLab.openDialog(registerModal);
      document.body.classList.add('no-scroll');
      setTimeout(() => document.getElementById('register-name').focus(), 80);
    });

    registerForm.addEventListener('submit', async (event) => {
      event.preventDefault();
      FabLab.showFormError(registerError, '');

      const value = (id) => document.getElementById(id).value.trim();
      const payload = {
        name: value('register-name'),
        username: value('register-username'),
        rm: value('register-rm'),
        password: document.getElementById('register-password').value,
        bio: value('register-bio'),
        github: value('register-github')
      };

      if (payload.name.length < 2) {
        FabLab.showFormError(registerError, 'Informe o nome completo do aluno.');
        return;
      }
      if (!/^[a-zA-Z0-9._-]{3,30}$/.test(payload.username)) {
        FabLab.showFormError(
          registerError,
          'O usuário deve ter de 3 a 30 caracteres (letras, números, ponto, hífen ou sublinhado).'
        );
        return;
      }
      if (!/^[a-zA-Z0-9]{2,20}$/.test(payload.rm)) {
        FabLab.showFormError(registerError, 'Informe um RM válido (somente letras e números).');
        return;
      }
      if (payload.password.length < 6) {
        FabLab.showFormError(registerError, 'A senha deve ter pelo menos 6 caracteres.');
        return;
      }

      FabLab.setButtonLoading(registerSubmit, true, 'Enviando...');
      try {
        await FabLab.api('/api/students/register', { method: 'POST', body: payload });
        FabLab.closeDialog(registerModal);
        document.body.classList.remove('no-scroll');
        FabLab.toast('Cadastro enviado. Aguarde a aprovação do administrador.');
        username.value = payload.username;
        password.value = '';
      } catch (error) {
        FabLab.showFormError(registerError, error.message);
      } finally {
        FabLab.setButtonLoading(registerSubmit, false);
      }
    });
  }
})();
