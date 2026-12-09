// OmniDesk - Modern Virtual Desktops for Windows 10 & 11
const invoke = window.__TAURI__ ? (window.__TAURI__.core ? window.__TAURI__.core.invoke : window.__TAURI__.invoke) : async () => [];
const { getCurrentWindow } = window.__TAURI__ && window.__TAURI__.window ? window.__TAURI__.window : { getCurrentWindow: () => null };
const appWindow = getCurrentWindow ? getCurrentWindow() : null;
const { listen } = window.__TAURI__ && window.__TAURI__.event ? window.__TAURI__.event : { listen: () => Promise.resolve(() => {}) };

const appVersionLabel = document.getElementById('app-version');
if (appVersionLabel && window.__TAURI__?.app) {
  window.__TAURI__.app.getVersion().then((version) => {
    appVersionLabel.textContent = `v${version}`;
    appVersionLabel.hidden = false;
  }).catch((error) => console.warn('Could not read the app version:', error));
}

const t = (key, params) => (window.OmniI18n ? window.OmniI18n.t(key, params) : key);

// DOM Elements
const viewSwitcher = document.getElementById('view-switcher');
const viewOptions = document.getElementById('view-options');
const quadGrid = document.getElementById('quad-grid');
const btnToggleOptions = document.getElementById('btn-toggle-options');
const btnMin = document.getElementById('btn-minimize');
const btnMax = document.getElementById('btn-maximize');
const btnClose = document.getElementById('btn-close');
const toastContainer = document.getElementById('toast-container');

// Options Form Elements
const chkAlt = document.getElementById('chk-alt');
const chkControl = document.getElementById('chk-control');
const chkShift = document.getElementById('chk-shift');
const chkWindows = document.getElementById('chk-windows');
const radioNumbers = document.getElementById('radio-numbers');
const radioFunctions = document.getElementById('radio-functions');
const chkAutostart = document.getElementById('chk-autostart');
const btnSaveOptions = document.getElementById('btn-save-options');
const btnCancelOptions = document.getElementById('btn-cancel-options');

// Taskbar Hotkey Elements
const chkTaskbarHotkey = document.getElementById('chk-taskbar-hotkey');
const btnRecordTaskbarHotkey = document.getElementById('btn-record-taskbar-hotkey');
const txtTaskbarHotkey = document.getElementById('txt-taskbar-hotkey');
const btnClearTaskbarHotkey = document.getElementById('btn-clear-taskbar-hotkey');

// Summon Hotkey Elements
const chkSummonHotkey = document.getElementById('chk-summon-hotkey');
const btnRecordSummonHotkey = document.getElementById('btn-record-summon-hotkey');
const txtSummonHotkey = document.getElementById('txt-summon-hotkey');
const btnClearSummonHotkey = document.getElementById('btn-clear-summon-hotkey');

// Modal Elements
const modalCreate = document.getElementById('modal-create-desk');
const modalDeskTitle = document.getElementById('modal-desk-title');
const modalDeskSub = document.getElementById('modal-desk-sub');
const modalCreateClose = document.getElementById('modal-create-close');
const btnCancelCreate = document.getElementById('btn-cancel-create');
const btnBackStep1 = document.getElementById('btn-back-step1');
const btnCreateStandard = document.getElementById('btn-create-standard');
const btnCreateSandbox = document.getElementById('btn-create-sandbox');
const stepBase = document.getElementById('create-step-base');
const stepSandbox = document.getElementById('create-step-sandbox');
const btnCreateSbIsolated = document.getElementById('btn-create-sb-isolated');
const btnCreateSbWindow = document.getElementById('btn-create-sb-window');
const chkRememberHotkeyMode = document.getElementById('chk-remember-hotkey-mode');

// Native VDesks Warning Elements
const modalNativeVDesks = document.getElementById('modal-native-vdesks');
const btnVDesksExit = document.getElementById('btn-vdesks-exit');
const btnVDesksAutoClose = document.getElementById('btn-vdesks-autoclose');

let pendingCreateId = null;
let createModalStep = 1; // 1: Standard vs Sandbox; 2: Isolated vs Window

function setCreateModalStep(step) {
  createModalStep = step;
  if (step === 1) {
    if (stepBase) stepBase.classList.remove('hidden');
    if (stepSandbox) stepSandbox.classList.add('hidden');
    if (btnBackStep1) btnBackStep1.classList.add('hidden');
    if (modalDeskSub) modalDeskSub.textContent = t('modal.create.subStep1');
    if (btnCreateStandard) btnCreateStandard.focus();
  } else {
    if (stepBase) stepBase.classList.add('hidden');
    if (stepSandbox) stepSandbox.classList.remove('hidden');
    if (btnBackStep1) btnBackStep1.classList.remove('hidden');
    if (modalDeskSub) modalDeskSub.textContent = t('modal.create.subStep2');
    if (btnCreateSbIsolated) btnCreateSbIsolated.focus();
  }
}

function openCreateModal(id) {
  pendingCreateId = id;
  if (modalDeskTitle) modalDeskTitle.textContent = t('modal.create.title', { id });
  setCreateModalStep(1);
  if (modalCreate) {
    modalCreate.classList.remove('hidden');
  }
}

function closeCreateModal() {
  pendingCreateId = null;
  createModalStep = 1;
  if (modalCreate) modalCreate.classList.add('hidden');
}

async function confirmCreateDesk(isSandbox, sandboxType = 'isolated') {
  if (!pendingCreateId) return;
  const id = pendingCreateId;
  const remember = chkRememberHotkeyMode ? chkRememberHotkeyMode.checked : false;
  closeCreateModal();

  try {
    await invoke('create_desktop', { id, isSandbox, sandboxType });
    if (remember) {
      let mode = 'standard';
      if (isSandbox) {
        mode = sandboxType === 'window' ? 'sandbox_window' : 'sandbox';
      }
      await invoke('set_hotkey_creation_mode', { mode });
    }
    const label = !isSandbox
      ? t('toast.createdStandard', { id })
      : (sandboxType === 'window'
          ? t('toast.createdWindowSandbox', { id })
          : t('toast.createdFullSandbox', { id }));
    showToast(label);
    await renderDesktops();
  } catch (err) {
    showToast(String(err));
  }
}

if (btnCreateStandard) btnCreateStandard.addEventListener('click', () => confirmCreateDesk(false, 'none'));
if (btnCreateSandbox) btnCreateSandbox.addEventListener('click', () => setCreateModalStep(2));
if (btnCreateSbIsolated) btnCreateSbIsolated.addEventListener('click', () => confirmCreateDesk(true, 'isolated'));
if (btnCreateSbWindow) btnCreateSbWindow.addEventListener('click', () => confirmCreateDesk(true, 'window'));
if (btnBackStep1) btnBackStep1.addEventListener('click', () => setCreateModalStep(1));
if (modalCreateClose) modalCreateClose.addEventListener('click', closeCreateModal);
if (btnCancelCreate) btnCancelCreate.addEventListener('click', closeCreateModal);
if (modalCreate) {
  modalCreate.addEventListener('click', (e) => {
    if (e.target === modalCreate) closeCreateModal();
  });
}

function closeNativeVDesksModal() {
  if (modalNativeVDesks) modalNativeVDesks.classList.add('hidden');
}

if (btnVDesksExit) {
  btnVDesksExit.addEventListener('click', async () => {
    btnVDesksExit.disabled = true;
    btnVDesksExit.textContent = t('modal.vdesks.exiting');
    try {
      await invoke('repair_audio_and_exit');
    } catch (_) {
      await invoke('close_app').catch(() => {});
    }
  });
}
if (btnVDesksAutoClose) {
  btnVDesksAutoClose.addEventListener('click', async () => {
    btnVDesksAutoClose.disabled = true;
    btnVDesksAutoClose.textContent = t('modal.vdesks.closing');
    try {
      const success = await invoke('close_native_virtual_desktops');
      if (success) {
        showToast(t('toast.vdesksClosed'));
        closeNativeVDesksModal();
      } else {
        showToast(t('toast.vdesksFailed'));
      }
    } catch (err) {
      showToast(t('toast.vdesksError', { err }));
    } finally {
      btnVDesksAutoClose.disabled = false;
      btnVDesksAutoClose.textContent = t('modal.vdesks.autoclose');
    }
  });
}

window.addEventListener('keydown', (e) => {
  if (modalCreate && !modalCreate.classList.contains('hidden')) {
    if (createModalStep === 1) {
      if (e.key === 'Escape') {
        e.preventDefault();
        closeCreateModal();
      } else if (e.key === 'Enter') {
        e.preventDefault();
        confirmCreateDesk(false, 'none');
      } else if (e.key.toLowerCase() === 's' || e.code === 'KeyS') {
        e.preventDefault();
        setCreateModalStep(2);
      }
    } else if (createModalStep === 2) {
      if (e.key === 'Escape') {
        e.preventDefault();
        setCreateModalStep(1);
      } else if (e.key === '1' || e.key === 'Enter') {
        e.preventDefault();
        confirmCreateDesk(true, 'isolated');
      } else if (e.key === '2' || e.key.toLowerCase() === 'w' || e.code === 'KeyW') {
        e.preventDefault();
        confirmCreateDesk(true, 'window');
      }
    }
  }
});

let toastTimer = null;
function showToast(text) {
  if (!toastContainer) return;
  toastContainer.textContent = text;
  toastContainer.classList.add('show');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => {
    toastContainer.classList.remove('show');
  }, 2200);
}

// 1. Titlebar Dragging & Maximize
const titlebar = document.querySelector('.titlebar');
if (titlebar) {
  if (appWindow) {
    titlebar.addEventListener('mousedown', (e) => {
      if (e.target.closest('button, input, a, .controls')) return;
      if (e.button === 0) {
        appWindow.startDragging();
      }
    });
  }
  titlebar.addEventListener('dblclick', async (e) => {
    if (e.target.closest('button, input, a, .controls')) return;
    await invoke('toggle_maximize_window');
    setTimeout(updateMaximizeState, 80);
  });
}

async function updateMaximizeState() {
  if (!appWindow) return;
  try {
    const isMax = await appWindow.isMaximized();
    if (isMax) {
      document.body.classList.add('maximized');
      if (btnMax) {
        btnMax.title = t('titlebar.restore');
        btnMax.innerHTML = '<svg viewBox="0 0 10 10"><path d="M3 3V1.5h5.5V7H7M1.5 3.5h5.5v5.5H1.5z" stroke="currentColor" stroke-width="1.1" fill="none"/></svg>';
      }
    } else {
      document.body.classList.remove('maximized');
      if (btnMax) {
        btnMax.title = t('titlebar.maximize');
        btnMax.innerHTML = '<svg viewBox="0 0 10 10"><rect x="1.5" y="1.5" width="7" height="7" stroke="currentColor" stroke-width="1.1" fill="none"/></svg>';
      }
    }
  } catch (e) {}
}

window.addEventListener('resize', () => {
  updateMaximizeState();
});

// 2. Window Controls
if (btnMin) {
  btnMin.addEventListener('click', () => invoke('minimize_window'));
}
if (btnMax) {
  btnMax.addEventListener('click', async () => {
    await invoke('toggle_maximize_window');
    setTimeout(updateMaximizeState, 80);
  });
}
if (btnClose) {
  btnClose.addEventListener('click', () => invoke('hide_window'));
}

// 3. View Navigation
function switchView(viewName) {
  if (viewName === 'options') {
    viewSwitcher.classList.add('hidden');
    viewOptions.classList.remove('hidden');
    btnToggleOptions.classList.add('active');
    invoke('set_hotkeys_paused', { paused: true });
    loadOptions();
  } else {
    stopRecording(false);
    viewOptions.classList.add('hidden');
    viewSwitcher.classList.remove('hidden');
    btnToggleOptions.classList.remove('active');
    invoke('set_hotkeys_paused', { paused: false });
    renderDesktops();
  }
}

btnToggleOptions.addEventListener('click', () => {
  if (viewOptions.classList.contains('hidden')) {
    switchView('options');
  } else {
    switchView('switcher');
  }
});

btnCancelOptions.addEventListener('click', () => {
  switchView('switcher');
});

let currentSettings = {
  alt: true,
  control: false,
  shift: false,
  windows: false,
  use_function_keys: false,
  autostart: false,
  taskbar_hotkey_enabled: true,
  taskbar_hotkey_mods: 0x3,
  taskbar_hotkey_vk: 0x42,
  taskbar_hotkey_text: 'Ctrl + Alt + B',
  summon_hotkey_enabled: true,
  summon_hotkey_mods: 0x3,
  summon_hotkey_vk: 0x4F,
  summon_hotkey_text: 'Ctrl + Alt + O',
};

let taskbarHotkeyState = {
  enabled: true,
  mods: 0x3,
  vk: 0x42,
  text: 'Ctrl + Alt + B',
};

let summonHotkeyState = {
  enabled: true,
  mods: 0x3,
  vk: 0x4F,
  text: 'Ctrl + Alt + O',
};

let activeRecorderTarget = null; // 'taskbar' | 'summon' | null
let pendingActiveChord = null;

function getKeyDisplayName(e) {
  const code = e.code;
  if (code && code.startsWith('Key')) {
    return code.substring(3).toUpperCase();
  }
  if (code && code.startsWith('Digit')) {
    return code.substring(5);
  }
  if (code && code.startsWith('Numpad')) {
    return code;
  }
  if (/^F\d+$/.test(code)) {
    return code;
  }
  switch (code) {
    case 'Space': return 'Space';
    case 'Tab': return 'Tab';
    case 'Enter': return 'Enter';
    case 'Backspace': return 'Backspace';
    case 'Delete': return 'Delete';
    case 'Insert': return 'Insert';
    case 'Home': return 'Home';
    case 'End': return 'End';
    case 'PageUp': return 'PageUp';
    case 'PageDown': return 'PageDown';
    case 'ArrowUp': return 'Up';
    case 'ArrowDown': return 'Down';
    case 'ArrowLeft': return 'Left';
    case 'ArrowRight': return 'Right';
    case 'Backquote': return '`';
    case 'Minus': return '-';
    case 'Equal': return '=';
    case 'BracketLeft': return '[';
    case 'BracketRight': return ']';
    case 'Backslash': return '\\';
    case 'Semicolon': return ';';
    case 'Quote': return "'";
    case 'Comma': return ',';
    case 'Period': return '.';
    case 'Slash': return '/';
    default:
      if (e.key && e.key.length === 1) return e.key.toUpperCase();
      return e.key || code || 'Key';
  }
}

function formatChord(mods, keyName) {
  const parts = [];
  if (mods & 0x8) parts.push('Win');
  if (mods & 0x2) parts.push('Ctrl');
  if (mods & 0x1) parts.push('Alt');
  if (mods & 0x4) parts.push('Shift');
  if (keyName) parts.push(keyName);
  return parts.join(' + ');
}

function startRecording(target) {
  activeRecorderTarget = target;
  pendingActiveChord = null;
  const btn = target === 'taskbar' ? btnRecordTaskbarHotkey : btnRecordSummonHotkey;
  const txt = target === 'taskbar' ? txtTaskbarHotkey : txtSummonHotkey;
  if (btn) btn.classList.add('recording');
  if (txt) txt.textContent = t('recorder.press');
}

function stopRecording(commit = false) {
  if (!activeRecorderTarget) return;
  const target = activeRecorderTarget;
  activeRecorderTarget = null;

  const btn = target === 'taskbar' ? btnRecordTaskbarHotkey : btnRecordSummonHotkey;
  const txt = target === 'taskbar' ? txtTaskbarHotkey : txtSummonHotkey;
  const state = target === 'taskbar' ? taskbarHotkeyState : summonHotkeyState;

  if (btn) btn.classList.remove('recording');
  if (commit && pendingActiveChord) {
    state.mods = pendingActiveChord.mods;
    state.vk = pendingActiveChord.vk;
    state.text = pendingActiveChord.text;
  }
  if (txt) {
    txt.textContent = state.text;
  }
  pendingActiveChord = null;
}

if (btnRecordTaskbarHotkey) {
  btnRecordTaskbarHotkey.addEventListener('click', (e) => {
    e.preventDefault();
    if (activeRecorderTarget === 'taskbar') {
      stopRecording(false);
    } else {
      stopRecording(false);
      startRecording('taskbar');
    }
  });
}

if (btnClearTaskbarHotkey) {
  btnClearTaskbarHotkey.addEventListener('click', (e) => {
    e.preventDefault();
    e.stopPropagation();
    taskbarHotkeyState.mods = 0x3;
    taskbarHotkeyState.vk = 0x42;
    taskbarHotkeyState.text = 'Ctrl + Alt + B';
    stopRecording(false);
    if (txtTaskbarHotkey) txtTaskbarHotkey.textContent = taskbarHotkeyState.text;
    showToast(t('toast.resetHotkey', { hotkey: 'Ctrl + Alt + B' }));
  });
}

if (btnRecordSummonHotkey) {
  btnRecordSummonHotkey.addEventListener('click', (e) => {
    e.preventDefault();
    if (activeRecorderTarget === 'summon') {
      stopRecording(false);
    } else {
      stopRecording(false);
      startRecording('summon');
    }
  });
}

if (btnClearSummonHotkey) {
  btnClearSummonHotkey.addEventListener('click', (e) => {
    e.preventDefault();
    e.stopPropagation();
    summonHotkeyState.mods = 0x3;
    summonHotkeyState.vk = 0x4F;
    summonHotkeyState.text = 'Ctrl + Alt + O';
    stopRecording(false);
    if (txtSummonHotkey) txtSummonHotkey.textContent = summonHotkeyState.text;
    showToast(t('toast.resetHotkey', { hotkey: 'Ctrl + Alt + O' }));
  });
}

document.addEventListener('mousedown', (e) => {
  if (activeRecorderTarget && !e.target.closest('#btn-record-taskbar-hotkey, #btn-record-summon-hotkey')) {
    stopRecording(false);
  }
});

function getHotkeyHint(id) {
  const num = id === 10 ? '0' : id;
  const parts = [];
  if (currentSettings.windows) parts.push('Win');
  if (currentSettings.control) parts.push('Ctrl');
  if (currentSettings.alt) parts.push('Alt');
  if (currentSettings.shift) parts.push('Shift');
  if (parts.length === 0) parts.push('Alt');
  const key = currentSettings.use_function_keys ? `F${id}` : num;
  return `${parts.join(' + ')} + ${key}`;
}

// 4. Render Dynamic Desktop Switcher Grid
async function renderDesktops() {
  try {
    try {
      const s = await invoke('get_settings');
      if (s) currentSettings = s;
    } catch (e) {}

    const list = await invoke('get_desktops');
    if (!list || !Array.isArray(list)) return;

    let sessions = {};
    try {
      sessions = await invoke('get_desktop_sessions');
    } catch (e) {
      sessions = {};
    }

    quadGrid.innerHTML = '';

    // Only render desktops that are currently created
    const createdDesktops = list.filter((desk) => desk.is_created);

    createdDesktops.forEach((desk) => {
      const card = document.createElement('div');
      card.className = `quad-card ${desk.is_active ? 'active' : ''}`;

      let previewHtml = '';
      if (desk.thumbnail) {
        previewHtml = `<img src="${desk.thumbnail}" class="quad-thumb-img" alt="${desk.name}">`;
      } else {
        previewHtml = `
          <div class="quad-empty-placeholder">
            <svg class="quad-placeholder-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
              <rect x="2" y="3" width="20" height="14" rx="2"/>
              <line x1="8" y1="21" x2="16" y2="21"/>
              <line x1="12" y1="17" x2="12" y2="21"/>
            </svg>
          </div>
        `;
      }

      let activeHtml = '';
      if (desk.is_active) {
        activeHtml = `<span class="quad-active-badge"><span class="quad-active-dot"></span> ${t('desk.active')}</span>`;
      }

      let deleteHtml = '';
      if (desk.id > 1) {
        deleteHtml = `<button class="quad-btn-delete" title="${t('desk.closeTitle')}" data-id="${desk.id}">✕</button>`;
      }

      let sandboxBadge = '';
      let wipeHtml = '';
      if (desk.is_sandbox) {
        if (desk.sandbox_type === 'window') {
          sandboxBadge = `<span class="quad-sandbox-badge window-sandbox" title="${t('desk.badge.windowTitle')}">${t('desk.badge.windowLabel')}</span>`;
        } else {
          sandboxBadge = `<span class="quad-sandbox-badge" title="${t('desk.badge.sandboxTitle')}">${t('desk.badge.sandboxLabel')}</span>`;
          wipeHtml = `<button class="quad-btn-session wipe" title="${t('desk.wipeTitle')}" data-id="${desk.id}">🧹</button>`;
        }
      }

      let sessionHtml = '';
      if (desk.id > 1) {
        const sess = sessions && sessions[desk.id];
        if (sess && sess.count > 0) {
          sessionHtml = `
            <div class="quad-session-wrap">
              <button class="quad-btn-session restore" title="${t('desk.session.restoreTitle', { count: sess.count })}" data-id="${desk.id}">
                <svg viewBox="0 0 24 24" width="11" height="11" fill="currentColor">
                  <polygon points="5 3 19 12 5 21 5 3"/>
                </svg>
                <span>${sess.count}</span>
              </button>
              <button class="quad-btn-session save" title="${t('desk.session.overwriteTitle')}" data-id="${desk.id}">
                <svg viewBox="0 0 24 24" width="11" height="11" fill="none" stroke="currentColor" stroke-width="2">
                  <path d="M19 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11l5 5v11a2 2 0 0 1-2 2z"/>
                  <polyline points="17 21 17 13 7 13 7 21"/>
                  <polyline points="7 3 7 8 15 8"/>
                </svg>
              </button>
              <button class="quad-btn-session clear" title="${t('desk.session.clearTitle')}" data-id="${desk.id}">✕</button>
              ${wipeHtml}
            </div>
          `;
        } else {
          sessionHtml = `
            <div class="quad-session-wrap">
              <button class="quad-btn-session save" title="${t('desk.session.saveTitle')}" data-id="${desk.id}">
                <svg viewBox="0 0 24 24" width="11" height="11" fill="none" stroke="currentColor" stroke-width="2">
                  <path d="M19 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11l5 5v11a2 2 0 0 1-2 2z"/>
                  <polyline points="17 21 17 13 7 13 7 21"/>
                  <polyline points="7 3 7 8 15 8"/>
                </svg>
                <span>${t('desk.session.save')}</span>
              </button>
              ${wipeHtml}
            </div>
          `;
        }
      }

      const deskLabel = t('desk.name', { id: desk.id });
      card.innerHTML = `
        <div class="quad-preview-area">
          ${previewHtml}
        </div>
        <div class="quad-header-bar">
          <div class="quad-title-wrap">
            <span class="quad-num-badge">${desk.id}</span>
            <span class="quad-title-text">${deskLabel}</span>
            ${sandboxBadge}
          </div>
          <div style="display: flex; align-items: center; gap: 5px;">
            ${sessionHtml}
            ${activeHtml}
            ${deleteHtml}
          </div>
        </div>
      `;

      card.addEventListener('click', async (e) => {
        if (e.target.closest('.quad-btn-delete, .quad-btn-session')) return;
        try {
          await invoke('switch_to_desktop', { id: desk.id });
          await renderDesktops();
        } catch (err) {
          showToast(String(err));
        }
      });

      const delBtn = card.querySelector('.quad-btn-delete');
      if (delBtn) {
        delBtn.addEventListener('click', async (e) => {
          e.stopPropagation();
          try {
            await invoke('delete_desktop', { id: desk.id });
            showToast(t('toast.deskClosed', { id: desk.id }));
            await renderDesktops();
          } catch (err) {
            showToast(String(err));
          }
        });
      }

      const saveBtn = card.querySelector('.quad-btn-session.save');
      if (saveBtn) {
        saveBtn.addEventListener('click', async (e) => {
          e.stopPropagation();
          try {
            const count = await invoke('save_desktop_session', { desktopId: desk.id });
            if (count > 0) {
              showToast(t('toast.sessionSaved', { count, id: desk.id }));
            } else {
              showToast(t('toast.sessionSavedEmpty', { id: desk.id }));
            }
            await renderDesktops();
          } catch (err) {
            showToast(String(err));
          }
        });
      }

      const restoreBtn = card.querySelector('.quad-btn-session.restore');
      if (restoreBtn) {
        restoreBtn.addEventListener('click', async (e) => {
          e.stopPropagation();
          try {
            const count = await invoke('restore_desktop_session', { desktopId: desk.id });
            showToast(t('toast.sessionRestored', { count, id: desk.id }));
            await renderDesktops();
          } catch (err) {
            showToast(String(err));
          }
        });
      }

      const clearBtn = card.querySelector('.quad-btn-session.clear');
      if (clearBtn) {
        clearBtn.addEventListener('click', async (e) => {
          e.stopPropagation();
          try {
            await invoke('clear_desktop_session', { desktopId: desk.id });
            showToast(t('toast.sessionCleared', { id: desk.id }));
            await renderDesktops();
          } catch (err) {
            showToast(String(err));
          }
        });
      }

      const wipeBtn = card.querySelector('.quad-btn-session.wipe');
      if (wipeBtn) {
        wipeBtn.addEventListener('click', async (e) => {
          e.stopPropagation();
          try {
            await invoke('wipe_sandbox', { desktopId: desk.id });
            showToast(t('toast.sandboxWiped', { id: desk.id }));
          } catch (err) {
            showToast(String(err));
          }
        });
      }

      quadGrid.appendChild(card);
    });

    // If less than 10 created, append the stylish Add Desktop card
    if (createdDesktops.length < 10) {
      const nextDesk = list.find((d) => !d.is_created);
      const nextId = nextDesk ? nextDesk.id : (createdDesktops.length + 1);
      const hotkeyHint = getHotkeyHint(nextId);

      const addCard = document.createElement('div');
      addCard.className = 'add-desk-card';
      addCard.title = t('desk.addTitle', { id: nextId, hotkey: hotkeyHint });
      addCard.innerHTML = `
        <div class="add-desk-plus">+</div>
        <div class="add-desk-title">${t('desk.addLabel', { id: nextId })}</div>
        <div class="add-desk-hotkey">${hotkeyHint}</div>
      `;
      addCard.addEventListener('click', () => {
        openCreateModal(nextId);
      });
      quadGrid.appendChild(addCard);
    }
  } catch (err) {
    console.error('Failed to get desktops:', err);
  }
}

// 5. Options Form Logic
async function loadOptions() {
  try {
    const s = await invoke('get_settings');
    if (!s) return;

    chkAlt.checked = !!s.alt;
    chkControl.checked = !!s.control;
    chkShift.checked = !!s.shift;
    chkWindows.checked = !!s.windows;

    if (s.use_function_keys) {
      radioFunctions.checked = true;
    } else {
      radioNumbers.checked = true;
    }

    chkAutostart.checked = !!s.autostart;

    if (chkTaskbarHotkey) chkTaskbarHotkey.checked = !!s.taskbar_hotkey_enabled;
    taskbarHotkeyState.enabled = !!s.taskbar_hotkey_enabled;
    taskbarHotkeyState.mods = typeof s.taskbar_hotkey_mods === 'number' ? s.taskbar_hotkey_mods : 0x3;
    taskbarHotkeyState.vk = typeof s.taskbar_hotkey_vk === 'number' ? s.taskbar_hotkey_vk : 0x42;
    taskbarHotkeyState.text = s.taskbar_hotkey_text || 'Ctrl + Alt + B';
    if (txtTaskbarHotkey) txtTaskbarHotkey.textContent = taskbarHotkeyState.text;

    if (chkSummonHotkey) chkSummonHotkey.checked = !!s.summon_hotkey_enabled;
    summonHotkeyState.enabled = !!s.summon_hotkey_enabled;
    summonHotkeyState.mods = typeof s.summon_hotkey_mods === 'number' ? s.summon_hotkey_mods : 0x3;
    summonHotkeyState.vk = typeof s.summon_hotkey_vk === 'number' ? s.summon_hotkey_vk : 0x4F;
    summonHotkeyState.text = s.summon_hotkey_text || 'Ctrl + Alt + O';
    if (txtSummonHotkey) txtSummonHotkey.textContent = summonHotkeyState.text;

    try {
      const mode = await invoke('get_hotkey_creation_mode');
      const r = document.getElementById(`radio-mode-${mode}`);
      if (r) r.checked = true;
    } catch (_) {}
  } catch (err) {
    console.error('Failed to load settings:', err);
  }
}

btnSaveOptions.addEventListener('click', async () => {
  const settings = {
    alt: chkAlt.checked,
    control: chkControl.checked,
    shift: chkShift.checked,
    windows: chkWindows.checked,
    use_function_keys: radioFunctions.checked,
    autostart: chkAutostart.checked,
    taskbar_hotkey_enabled: chkTaskbarHotkey ? chkTaskbarHotkey.checked : taskbarHotkeyState.enabled,
    taskbar_hotkey_mods: taskbarHotkeyState.mods,
    taskbar_hotkey_vk: taskbarHotkeyState.vk,
    taskbar_hotkey_text: taskbarHotkeyState.text,
    summon_hotkey_enabled: chkSummonHotkey ? chkSummonHotkey.checked : summonHotkeyState.enabled,
    summon_hotkey_mods: summonHotkeyState.mods,
    summon_hotkey_vk: summonHotkeyState.vk,
    summon_hotkey_text: summonHotkeyState.text,
  };

  const selMode = document.querySelector('input[name="hotkey-mode"]:checked');
  if (selMode) {
    try {
      await invoke('set_hotkey_creation_mode', { mode: selMode.value });
    } catch (_) {}
  }

  try {
    await invoke('save_settings', { settings });
    showToast(t('toast.optionsSaved'));
    setTimeout(() => {
      switchView('switcher');
    }, 400);
  } catch (err) {
    showToast(String(err));
  }
});

const btnRepairExit = document.getElementById('btn-repair-exit');
if (btnRepairExit) {
  btnRepairExit.addEventListener('click', async () => {
    btnRepairExit.disabled = true;
    btnRepairExit.style.opacity = '0.6';
    showToast(t('toast.restartingExit'));
    try {
      await invoke('repair_audio_and_exit');
    } catch (err) {
      console.error(err);
      showToast(t('toast.error', { err }));
      btnRepairExit.disabled = false;
      btnRepairExit.style.opacity = '1';
    }
  });
}

// 6. WebView2 Hardening & Anti-Alerts
window.alert = (msg) => showToast(String(msg));
window.confirm = (msg) => { showToast(String(msg)); return false; };
window.prompt = () => null;

window.addEventListener('dragover', (e) => e.preventDefault(), false);
window.addEventListener('drop', (e) => e.preventDefault(), false);

// Chord-Release Protocol (Discord / OBS Style) & Hotkey Recorder
window.addEventListener('keydown', (e) => {
  if (activeRecorderTarget) {
    if (!e.isTrusted) return;

    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      stopRecording(false);
      showToast(t('toast.recordingCancelled'));
      return;
    }

    e.preventDefault();
    e.stopPropagation();

    let mods = 0;
    if (e.altKey) mods |= 0x1;
    if (e.ctrlKey) mods |= 0x2;
    if (e.shiftKey) mods |= 0x4;
    if (e.metaKey) mods |= 0x8;

    const txt = activeRecorderTarget === 'taskbar' ? txtTaskbarHotkey : txtSummonHotkey;

    const isModifierKey = ['Control', 'Alt', 'Shift', 'Meta'].includes(e.key);
    if (isModifierKey) {
      const preview = formatChord(mods, '');
      if (txt) txt.textContent = preview ? `${preview} + ...` : t('recorder.press');
      return;
    }

    // Primary key pressed
    const isFunctionKey = /^F\d+$/.test(e.code);
    if (mods === 0 && !isFunctionKey) {
      showToast(t('toast.recordingInvalid'));
      return;
    }

    const keyName = getKeyDisplayName(e);
    const vk = e.keyCode; // Win32 Virtual Key code
    const chordText = formatChord(mods, keyName);

    pendingActiveChord = { mods, vk, text: chordText };
    if (txt) txt.textContent = t('recorder.release', { chord: chordText });
    return;
  }

  // Quick Return / Escape back to previous desktop
  if (e.key === 'Escape') {
    if (viewOptions.classList.contains('hidden') && (!modalCreate || modalCreate.classList.contains('hidden'))) {
      e.preventDefault();
      invoke('hide_window');
      return;
    }
  }

  const isReload = (e.ctrlKey && (e.key === 'r' || e.key === 'R')) || e.key === 'F5';
  const isBrowserAction = e.ctrlKey && ['p', 's', 'o', 'u', 'h', 'j'].includes(e.key.toLowerCase());
  if (isReload || isBrowserAction) {
    e.preventDefault();
  }
}, true);

window.addEventListener('keyup', (e) => {
  if (!activeRecorderTarget || !e.isTrusted) return;
  if (pendingActiveChord) {
    e.preventDefault();
    e.stopPropagation();
    const recordedText = pendingActiveChord.text;
    stopRecording(true);
    showToast(t('toast.hotkeySet', { hotkey: recordedText }));
  }
}, true);

// 7. Event listeners from backend
if (listen) {
  listen('navigate-view', (event) => {
    switchView(event.payload);
  });
  listen('prompt-create-desktop', (event) => {
    switchView('switcher');
    openCreateModal(event.payload);
  });
}

// 8. Auto-refresh when window focused
window.addEventListener('focus', () => {
  renderDesktops();
  checkNativeVirtualDesktopsWarning();
});

async function checkNativeVirtualDesktopsWarning() {
  try {
    const hasVDesks = await invoke('detect_native_virtual_desktops');
    if (hasVDesks) {
      if (modalNativeVDesks) modalNativeVDesks.classList.remove('hidden');
    } else {
      if (modalNativeVDesks) modalNativeVDesks.classList.add('hidden');
    }
  } catch (_) {}
}

// 9. Language Switcher & i18n Initialization
async function applyLanguage(lang, { syncBackend = true } = {}) {
  if (!window.OmniI18n) return;
  const normalized = window.OmniI18n.setStoredLang(lang);
  window.OmniI18n.applyTranslations(document);

  if (modalCreate && !modalCreate.classList.contains('hidden') && pendingCreateId) {
    if (modalDeskTitle) modalDeskTitle.textContent = t('modal.create.title', { id: pendingCreateId });
    if (modalDeskSub) {
      modalDeskSub.textContent = t(createModalStep === 1 ? 'modal.create.subStep1' : 'modal.create.subStep2');
    }
  }
  if (activeRecorderTarget && !pendingActiveChord) {
    const txt = activeRecorderTarget === 'taskbar' ? txtTaskbarHotkey : txtSummonHotkey;
    if (txt) txt.textContent = t('recorder.press');
  }

  updateMaximizeState();

  if (syncBackend) {
    try {
      await invoke('set_language', { lang: normalized });
    } catch (_) {}
  }

  await renderDesktops();
}

document.querySelectorAll('.lang-btn[data-lang]').forEach((btn) => {
  btn.addEventListener('click', (e) => {
    e.stopPropagation();
    const lang = btn.getAttribute('data-lang');
    applyLanguage(lang, { syncBackend: true });
  });
});

// Initial boot: strictly use saved preference or 'en' (never OS/browser locale)
(async function initBoot() {
  if (window.OmniI18n) {
    const initialLang = window.OmniI18n.getSavedLang();
    window.OmniI18n.applyTranslations(document);
    try {
      await invoke('set_language', { lang: initialLang });
    } catch (_) {}
  }
  await renderDesktops();
  await updateMaximizeState();
  await checkNativeVirtualDesktopsWarning();
})();
