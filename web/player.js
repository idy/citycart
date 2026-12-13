const canvas = document.querySelector("canvas");
const statusText = document.querySelector("#status");
const enableSound = document.querySelector("#enable-sound");
const observedAudio = new WeakSet();
enableSound.textContent = navigator.language.toLowerCase().startsWith("zh") ? "开启声音" : "Enable sound";

function startedAudio() {
  const backend = globalThis.miniaudio;
  return (backend?.devices ?? [])
    .filter(device => device && device.state === backend.device_state.started)
    .map(device => device.webaudio)
    .filter(context => context && context.state !== "closed");
}

function audioBlocked() {
  return startedAudio().some(context => context.state === "suspended" || context.state === "interrupted");
}

function updateSoundButton() {
  enableSound.hidden = globalThis.gizletInput?.hosted || !audioBlocked();
}

function watchAudio() {
  for (const context of startedAudio()) {
    if (observedAudio.has(context)) continue;
    observedAudio.add(context);
    context.addEventListener("statechange", updateSoundButton);
  }
  updateSoundButton();
}

function unlockAudio(event) {
  if (event.isTrusted && audioBlocked()) globalThis.miniaudio?.unlock?.();
}

// On its own the game receives the original gesture. The store keeps events
// in its outer player and delegates autoplay, so retry on forwarded input too.
for (const event of ["mousedown", "pointerup", "touchend", "keydown"]) {
  document.addEventListener(event, unlockAudio, true);
}
enableSound.addEventListener("click", unlockAudio);
window.addEventListener("message", event => {
  if (!globalThis.gizletInput?.hosted || event.source !== parent) return;
  const { protocol, state } = event.data ?? {};
  if (protocol === "gizlet-input/v1" && Number.isInteger(state?.presses) && state.presses !== 0) unlockAudio(event);
});

var Module = {
  canvas,
  onAbort(reason) {
    enableSound.hidden = true;
    statusText.hidden = false;
    statusText.textContent = `Game could not start: ${reason}`;
  },
};
globalThis.ccScreen = function (screen, paused = false) {
  canvas.dataset.paused = String(paused);
  if (!canvas.dataset.screen && !globalThis.gizletInput?.hosted) canvas.focus();
  canvas.dataset.screen = screen;
  statusText.hidden = true;
  watchAudio();
};
