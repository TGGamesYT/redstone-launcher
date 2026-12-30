// "Show in folder" for anything an instance or a server holds: a mod, a pack,
// a world, a screenshot. The backend opens the system file manager on the
// folder with the item selected (content:reveal), so the button needs only
// whose it is and where it sits inside its folder.
(function () {
  const ipc = () => window.ipcRenderer || (window.require && window.require('electron').ipcRenderer);

  // owner: 'instance' | 'server'; id: the instance id / server name;
  // rel: the path inside that folder ("mods/sodium.jar", "saves/My World").
  window.revealIn = async (owner, id, rel) => {
    const r = await ipc().invoke('content:reveal', { owner, id, rel }).catch((e) => ({ success: false, error: String(e && e.message || e) }));
    if (r && r.success === false && window.uiAlert) window.uiAlert(r.error || 'Could not open the folder', 'Show in folder');
    return r;
  };

  // The button, styled like the card's other action buttons.
  window.revealButton = (owner, id, rel, cls = 'card-action-btn') => {
    const b = document.createElement('button');
    b.className = cls + ' reveal-btn';
    b.type = 'button';
    b.title = 'Show in folder';
    b.setAttribute('aria-label', 'Show in folder');
    b.innerHTML = '<i class="material-icons">folder_open</i>';
    b.onclick = (e) => { e.stopPropagation(); e.preventDefault(); window.revealIn(owner, id, typeof rel === 'function' ? rel() : rel); };
    return b;
  };

  // The item's own file (or folder) name, as a quiet line under its details.
  window.fileNameLine = (name, folder = false) => {
    const d = document.createElement('div');
    d.className = 'profile-file';
    d.title = name;
    d.innerHTML = `<i class="material-icons">${folder ? 'folder' : 'description'}</i>`;
    const t = document.createElement('span');
    t.textContent = name;
    d.appendChild(t);
    return d;
  };
})();
