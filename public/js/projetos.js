'use strict';

// Aba Projetos: feed, curtidas, comentários, compartilhamento e autoria
// compartilhada entre professor e aluno.
(() => {
  const state = {
    user: null,
    posts: [],
    images: [],
    uploading: false,
    coauthorPostId: null
  };

  const elements = {
    feed: document.getElementById('feed'),
    loading: document.getElementById('feed-loading'),
    template: document.getElementById('post-template'),
    form: document.getElementById('post-form'),
    title: document.getElementById('post-title'),
    body: document.getElementById('post-body'),
    error: document.getElementById('post-error'),
    submit: document.getElementById('post-submit'),
    note: document.getElementById('composer-note'),
    imageInput: document.getElementById('post-image'),
    pickImage: document.getElementById('pick-image'),
    removeImage: document.getElementById('remove-image'),
    imageName: document.getElementById('image-name'),
    imagePreviews: document.getElementById('image-previews'),
    userAvatar: document.getElementById('user-avatar'),
    userName: document.getElementById('user-name'),
    teacherBadge: document.getElementById('user-teacher-badge'),
    adminLink: document.getElementById('admin-link'),
    agendaLink: document.getElementById('agenda-link'),
    logout: document.getElementById('logout'),
    profileAvatar: document.getElementById('profile-avatar'),
    profileName: document.getElementById('profile-name'),
    profileUsername: document.getElementById('profile-username'),
    profileRole: document.getElementById('profile-role'),
    profileRm: document.getElementById('profile-rm'),
    profileBio: document.getElementById('profile-bio'),
    profileGithub: document.getElementById('profile-github'),
    profileGithubEmpty: document.getElementById('profile-github-empty'),
    coauthorModal: document.getElementById('coauthor-modal'),
    coauthorForm: document.getElementById('coauthor-form'),
    coauthorUsername: document.getElementById('coauthor-username'),
    coauthorError: document.getElementById('coauthor-error'),
    coauthorSubmit: document.getElementById('coauthor-submit')
  };

  const icons = {
    teacher:
      '<svg viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path d="M12 4 2.5 8.3 12 12.6l7.4-3.4V15h1.8V8.3L12 4Z"/><path d="M6.2 12.1v3.5c0 1.7 2.6 3 5.8 3s5.8-1.3 5.8-3v-3.5L12 14.8l-5.8-2.7Z"/></svg>'
  };

  function isStaff() {
    return state.user && (state.user.role === 'user' || state.user.role === 'admin');
  }

  function timeAgo(value) {
    const date = new Date(value);
    if (Number.isNaN(date.getTime())) return '';
    const minutes = Math.floor((Date.now() - date.getTime()) / 60000);
    if (minutes < 1) return 'agora';
    if (minutes < 60) return `${minutes} min`;
    const hours = Math.floor(minutes / 60);
    if (hours < 24) return `${hours} h`;
    const days = Math.floor(hours / 24);
    if (days < 7) return `${days} d`;
    return FabLab.formatDateShort(value);
  }

  function roleLabel(user) {
    if (!user) return '';
    if (user.role === 'admin') return 'Administração';
    if (user.role === 'student') return 'Aluno';
    return 'Professor';
  }

  function githubHref(value) {
    const github = String(value || '').trim();
    if (!github) return '';
    return /^https?:\/\//i.test(github) ? github : `https://github.com/${github}`;
  }

  function renderUser() {
    const user = state.user;
    const initials = FabLab.initials(user.name);

    elements.userAvatar.textContent = initials;
    elements.userName.textContent = user.name;
    elements.teacherBadge.hidden = user.role !== 'user';
    elements.adminLink.hidden = user.role !== 'admin';
    elements.agendaLink.hidden = user.role === 'student';

    elements.profileAvatar.textContent = initials;
    elements.profileName.textContent = user.name;
    elements.profileUsername.textContent = `@${user.username}`;
    elements.profileRole.textContent = roleLabel(user);
    elements.profileRm.textContent = user.rm || '—';
    elements.profileBio.textContent = user.bio || '—';

    const href = githubHref(user.github);
    elements.profileGithub.hidden = !href;
    elements.profileGithubEmpty.hidden = Boolean(href);
    if (href) elements.profileGithub.href = href;

    const student = user.role === 'student';
    elements.note.textContent = student
      ? 'Seu projeto é enviado para o administrador aprovar antes de aparecer para todos.'
      : 'Compartilhe o que você criou, com fotos e detalhes do processo.';
    elements.submit.textContent = student ? 'Enviar para aprovação' : 'Publicar';
  }

  function authorNames(post) {
    const wrapper = document.createDocumentFragment();
    const owners = [post.author, post.coauthor].filter(Boolean);

    owners.forEach((owner, index) => {
      if (index > 0) {
        const separator = document.createElement('span');
        separator.className = 'post-sep';
        separator.textContent = 'e';
        wrapper.append(separator);
      }
      const name = document.createElement('span');
      name.textContent = owner.name;
      wrapper.append(name);

      if (owner.teacher) {
        const badge = document.createElement('span');
        badge.className = 'teacher-badge';
        badge.title = 'Professor';
        badge.innerHTML = icons.teacher;
        wrapper.append(badge);
      }
    });

    return wrapper;
  }

  function metaText(post) {
    const owners = [post.author, post.coauthor].filter(Boolean);
    const handles = owners.map((owner) => `@${owner.username}`).join(' e ');
    return `${handles} · ${timeAgo(post.createdAt)}`;
  }

  function renderComments(post, list) {
    list.textContent = '';
    for (const comment of post.comments) {
      const item = document.createElement('li');
      item.className = 'comment-item';

      const author = document.createElement('strong');
      author.textContent = comment.author ? comment.author.name : 'Conta removida';

      const text = document.createElement('span');
      text.textContent = ` ${comment.body}`;

      item.append(author, text);
      list.append(item);
    }
  }

  // Corações subindo do botão depois que a curtida é registrada.
  function popHearts(button) {
    const burst = document.createElement('span');
    burst.className = 'like-burst';
    burst.setAttribute('aria-hidden', 'true');
    [-10, 0, 10].forEach((offset, index) => {
      const heart = document.createElement('i');
      heart.textContent = '♥';
      heart.style.setProperty('--dx', `${offset}px`);
      heart.style.animationDelay = `${index * 60}ms`;
      burst.append(heart);
    });
    button.append(burst);
    window.setTimeout(() => burst.remove(), 1100);
  }

  function renderPost(post) {
    const node = elements.template.content.firstElementChild.cloneNode(true);
    node.dataset.postId = post.id;
    node.id = `post-${post.id}`;

    // Feedback imediato no botão, antes da resposta da API.
    const bump = (button) => {
      button.classList.remove('is-pop');
      void button.offsetWidth;
      button.classList.add('is-pop');
    };

    node.querySelector('.post-avatar').textContent = FabLab.initials(post.author ? post.author.name : '?');
    node.querySelector('.post-authors').append(authorNames(post));
    node.querySelector('.post-meta').textContent = metaText(post);
    node.querySelector('.post-text h2').textContent = post.title;

    const body = node.querySelector('.post-body');
    body.textContent = post.body;
    body.hidden = !post.body;

    const images = post.images && post.images.length ? post.images : post.imageUrl ? [post.imageUrl] : [];
    if (images.length) {
      const gallery = node.querySelector('.post-images');
      gallery.hidden = false;
      gallery.classList.toggle('is-single', images.length === 1);
      for (const src of images) {
        const image = document.createElement('img');
        image.src = src;
        image.alt = 'Imagem do projeto';
        image.loading = 'lazy';
        gallery.append(image);
      }
    }

    const status = node.querySelector('.post-status');
    if (post.status === 'pending') {
      status.textContent = 'Aguardando aprovação';
      status.hidden = false;
    } else if (post.status === 'rejected') {
      status.textContent = 'Não aprovado';
      status.hidden = false;
      status.classList.add('is-rejected');
    }

    const likeButton = node.querySelector('[data-like]');
    const likeCount = node.querySelector('.like-count');
    likeCount.textContent = String(post.likeCount);
    likeButton.classList.toggle('is-active', post.likedByMe);
    likeButton.setAttribute('aria-pressed', String(post.likedByMe));

    node.querySelector('.comment-count').textContent = String(post.commentCount);
    node.querySelector('.share-count').textContent = String(post.shareCount);

    const commentList = node.querySelector('.comment-list');
    renderComments(post, commentList);

    const coauthorButton = node.querySelector('[data-coauthor]');
    coauthorButton.hidden = !post.canSetCoauthor;
    coauthorButton.textContent = post.coauthor ? 'Trocar aluno do projeto' : 'Compartilhar autoria';

    const deleteButton = node.querySelector('[data-delete]');
    deleteButton.hidden = !post.canDelete;

    likeButton.addEventListener('click', async () => {
      bump(likeButton);
      try {
        const result = await FabLab.api(`/api/posts/${encodeURIComponent(post.id)}/like`, {
          method: 'POST'
        });
        post.likedByMe = result.liked;
        post.likeCount = result.count;
        likeCount.textContent = String(result.count);
        likeButton.classList.toggle('is-active', result.liked);
        likeButton.setAttribute('aria-pressed', String(result.liked));
        if (result.liked) {
          likeButton.classList.remove('is-like-pop');
          void likeButton.offsetWidth;
          likeButton.classList.add('is-like-pop');
          popHearts(likeButton);
        }
      } catch (error) {
        FabLab.toast(error.message, 'error');
      }
    });

    const commentButton = node.querySelector('[data-comment]');
    commentButton.addEventListener('click', () => {
      bump(commentButton);
      node.querySelector('.comment-form input').focus();
    });

    const shareButton = node.querySelector('[data-share]');
    shareButton.addEventListener('click', async () => {
      bump(shareButton);
      let result;
      try {
        result = await FabLab.api(`/api/posts/${encodeURIComponent(post.id)}/share`, {
          method: 'POST'
        });
      } catch (error) {
        FabLab.toast(error.message, 'error');
        return;
      }

      // O servidor já registrou o compartilhamento; o contador não espera o
      // seletor nativo nem a área de transferência.
      post.shareCount = result.count;
      node.querySelector('.share-count').textContent = String(result.count);

      const shareUrl = result.url || `${location.origin}/projetos#post-${post.id}`;
      try {
        if (navigator.share) {
          await navigator.share({ title: post.title, text: `${post.title} — Rede Fab Lab`, url: shareUrl });
        } else if (navigator.clipboard && navigator.clipboard.writeText) {
          await navigator.clipboard.writeText(shareUrl);
          FabLab.toast('Link copiado.');
        } else {
          window.prompt('Copie o link do projeto:', shareUrl);
        }
      } catch (error) {
        if (error && error.name === 'AbortError') return;
        window.prompt('Copie o link do projeto:', shareUrl);
      }
    });

    coauthorButton.addEventListener('click', () => {
      bump(coauthorButton);
      openCoauthor(post);
    });
    deleteButton.addEventListener('click', () => {
      bump(deleteButton);
      deletePost(post);
    });

    node.querySelector('[data-comment-form]').addEventListener('submit', async (event) => {
      event.preventDefault();
      const input = event.currentTarget.querySelector('input');
      const text = input.value.trim();
      if (!text) return;

      const button = event.currentTarget.querySelector('button');
      FabLab.setButtonLoading(button, true, 'Enviando...');
      try {
        const result = await FabLab.api(`/api/posts/${encodeURIComponent(post.id)}/comments`, {
          method: 'POST',
          body: { body: text }
        });
        post.comments.push(result.comment);
        post.commentCount += 1;
        renderComments(post, commentList);
        node.querySelector('.comment-count').textContent = String(post.commentCount);
        input.value = '';
      } catch (error) {
        FabLab.toast(error.message, 'error');
      } finally {
        FabLab.setButtonLoading(button, false);
      }
    });

    return node;
  }

  function renderFeed() {
    elements.feed.textContent = '';
    elements.loading.hidden = true;

    if (state.posts.length === 0) {
      const empty = document.createElement('p');
      empty.className = 'card feed-empty muted';
      empty.textContent = 'Nenhum projeto publicado ainda. Seja o primeiro a compartilhar.';
      elements.feed.append(empty);
      return;
    }

    for (const post of state.posts) elements.feed.append(renderPost(post));
    highlightFromHash();
  }

  function highlightFromHash() {
    const match = location.hash.match(/^#post-(.+)$/);
    if (!match) return;
    const node = document.getElementById(`post-${match[1]}`);
    if (!node) return;
    node.scrollIntoView({ behavior: 'smooth', block: 'center' });
    node.classList.add('is-highlighted');
    setTimeout(() => node.classList.remove('is-highlighted'), 2400);
  }

  async function loadPosts() {
    const data = await FabLab.api('/api/posts');
    state.posts = data.posts || [];
    renderFeed();
  }

  async function deletePost(post) {
    if (!window.confirm('Excluir este projeto? Os comentários e curtidas vão junto.')) return;
    try {
      await FabLab.api(`/api/posts/${encodeURIComponent(post.id)}`, { method: 'DELETE' });
      state.posts = state.posts.filter((item) => item.id !== post.id);
      renderFeed();
      FabLab.toast('Projeto excluído.');
    } catch (error) {
      FabLab.toast(error.message, 'error');
    }
  }

  function openCoauthor(post) {
    state.coauthorPostId = post.id;
    elements.coauthorForm.reset();
    FabLab.showFormError(elements.coauthorError, '');
    elements.coauthorUsername.value = post.coauthor ? post.coauthor.username : '';
    FabLab.openDialog(elements.coauthorModal);
    document.body.classList.add('no-scroll');
    setTimeout(() => elements.coauthorUsername.focus(), 80);
  }

  /* ------------------------------ Imagem ------------------------------ */

  async function compressImage(file) {
    if (!/^image\//.test(file.type)) throw new Error('Escolha um arquivo de imagem.');
    if (file.size > 10 * 1024 * 1024) throw new Error('A imagem original deve ter no máximo 10 MB.');

    const bitmap = await createImageBitmap(file);
    const scale = Math.min(1, 1600 / Math.max(bitmap.width, bitmap.height));
    const canvas = document.createElement('canvas');
    canvas.width = Math.max(1, Math.round(bitmap.width * scale));
    canvas.height = Math.max(1, Math.round(bitmap.height * scale));

    const context = canvas.getContext('2d');
    context.fillStyle = '#ffffff';
    context.fillRect(0, 0, canvas.width, canvas.height);
    context.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
    bitmap.close();

    for (const quality of [0.82, 0.7, 0.6]) {
      const dataUrl = canvas.toDataURL('image/jpeg', quality);
      if (dataUrl.length <= 3_600_000) return dataUrl;
    }
    throw new Error('Imagem muito grande. Tente uma foto menor.');
  }

  const MAX_IMAGES = 5;

  function renderImagePreviews() {
    elements.imagePreviews.textContent = '';
    state.images.forEach((src, index) => {
      const item = document.createElement('div');
      item.className = 'composer-thumb';

      const image = document.createElement('img');
      image.src = src;
      image.alt = `Imagem ${index + 1} do projeto`;

      const remove = document.createElement('button');
      remove.type = 'button';
      remove.className = 'composer-thumb-remove';
      remove.setAttribute('aria-label', 'Remover imagem');
      remove.textContent = '×';
      remove.addEventListener('click', () => {
        state.images.splice(index, 1);
        renderImagePreviews();
      });

      item.append(image, remove);
      elements.imagePreviews.append(item);
    });

    elements.imagePreviews.hidden = state.images.length === 0;
    elements.removeImage.hidden = state.images.length === 0;
    elements.imageName.textContent = state.images.length
      ? `${state.images.length} de ${MAX_IMAGES} imagens`
      : 'Nenhuma imagem selecionada';
  }

  function clearImages() {
    state.images = [];
    elements.imageInput.value = '';
    renderImagePreviews();
  }

  async function pickImages(fileList) {
    const files = Array.from(fileList || []);
    if (!files.length) return;

    const room = MAX_IMAGES - state.images.length;
    if (room <= 0) {
      elements.imageInput.value = '';
      FabLab.toast(`Cada projeto aceita no máximo ${MAX_IMAGES} imagens.`, 'error');
      return;
    }
    if (files.length > room) {
      FabLab.toast(`Só cabem mais ${room} imagem(ns) neste projeto.`, 'error');
    }

    state.uploading = true;
    elements.submit.disabled = true;
    elements.imageName.textContent = 'Enviando imagens...';

    try {
      for (const file of files.slice(0, room)) {
        const dataUrl = await compressImage(file);
        const result = await FabLab.api('/api/upload/image', {
          method: 'POST',
          body: { image: dataUrl }
        });
        state.images.push(result.displayUrl || result.url);
        renderImagePreviews();
      }
    } catch (error) {
      FabLab.toast(error.message, 'error');
    } finally {
      elements.imageInput.value = '';
      state.uploading = false;
      elements.submit.disabled = false;
      renderImagePreviews();
    }
  }

  /* ------------------------------- Eventos ------------------------------ */

  function wireEvents() {
    FabLab.wireDialogClose(elements.coauthorModal);

    elements.pickImage.addEventListener('click', () => elements.imageInput.click());
    elements.imageInput.addEventListener('change', () => pickImages(elements.imageInput.files));
    elements.removeImage.addEventListener('click', clearImages);

    elements.form.addEventListener('submit', async (event) => {
      event.preventDefault();
      FabLab.showFormError(elements.error, '');

      const title = elements.title.value.trim();
      const body = elements.body.value.trim();
      if (title.length < 3) {
        FabLab.showFormError(elements.error, 'Dê um título de pelo menos 3 caracteres ao projeto.');
        return;
      }
      if (!body && state.images.length === 0) {
        FabLab.showFormError(elements.error, 'Escreva sobre o projeto ou envie uma imagem.');
        return;
      }
      if (state.uploading) {
        FabLab.showFormError(elements.error, 'Aguarde o envio das imagens terminar.');
        return;
      }

      FabLab.setButtonLoading(
        elements.submit,
        true,
        isStaff() ? 'Publicando...' : 'Enviando...'
      );
      try {
        await FabLab.api('/api/posts', {
          method: 'POST',
          body: { title, body, images: state.images }
        });
        elements.form.reset();
        clearImages();
        await loadPosts();
        FabLab.toast(
          isStaff()
            ? 'Projeto publicado.'
            : 'Projeto enviado. Aguarde a aprovação do administrador.'
        );
      } catch (error) {
        FabLab.showFormError(elements.error, error.message);
      } finally {
        FabLab.setButtonLoading(elements.submit, false);
      }
    });

    elements.coauthorForm.addEventListener('submit', async (event) => {
      event.preventDefault();
      FabLab.showFormError(elements.coauthorError, '');

      const username = elements.coauthorUsername.value.trim().replace(/^@/, '');
      if (!username) {
        FabLab.showFormError(elements.coauthorError, 'Informe o nome de usuário do aluno.');
        return;
      }

      FabLab.setButtonLoading(elements.coauthorSubmit, true, 'Compartilhando...');
      try {
        const result = await FabLab.api(
          `/api/posts/${encodeURIComponent(state.coauthorPostId)}/coauthor`,
          { method: 'POST', body: { username } }
        );
        const index = state.posts.findIndex((post) => post.id === state.coauthorPostId);
        if (index >= 0) state.posts[index] = result.post;
        FabLab.closeDialog(elements.coauthorModal);
        document.body.classList.remove('no-scroll');
        renderFeed();
        FabLab.toast('Autoria compartilhada com o aluno.');
      } catch (error) {
        FabLab.showFormError(elements.coauthorError, error.message);
      } finally {
        FabLab.setButtonLoading(elements.coauthorSubmit, false);
      }
    });

    elements.logout.addEventListener('click', async () => {
      try {
        await FabLab.api('/api/logout', { method: 'POST' });
      } catch {
        // segue para o login mesmo se a chamada falhar
      }
      window.location.replace('/');
    });
  }

  async function init() {
    try {
      const me = await FabLab.api('/api/me');
      state.user = me.user;
    } catch {
      window.location.replace('/');
      return;
    }

    renderUser();
    wireEvents();

    try {
      await loadPosts();
    } catch (error) {
      if (error.status === 401) {
        window.location.replace('/');
        return;
      }
      elements.loading.textContent = 'Não foi possível carregar os projetos. Atualize a página.';
      FabLab.toast(error.message, 'error');
    }
  }

  init();
})();
