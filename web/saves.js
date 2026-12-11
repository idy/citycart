addToLibrary({
  cc_screen_pixels(axis) {
    const viewport = globalThis.gizletViewport;
    if (viewport) return axis === 0 ? viewport.pixelWidth : viewport.pixelHeight;
    const canvas = document.querySelector("#canvas");
    const size = axis === 0 ? canvas.clientWidth : canvas.clientHeight;
    return Math.max(1, Math.round(size * (globalThis.devicePixelRatio || 1)));
  },
  cc_restore_save__deps: ["$FS"],
  cc_restore_save() {
    try {
      const data = globalThis.gizletInput.storage.getItem("io.github.idy.citycart.save.v1");
      if (data !== null) {
        FS.mkdirTree("/save");
        FS.writeFile("/save/save.json", data);
      }
    } catch (error) { console.warn("Could not restore CityCart save", error.message); }
  },
  cc_flush_save__deps: ["$FS"],
  cc_flush_save() {
    try {
      globalThis.gizletInput.storage.setItem(
        "io.github.idy.citycart.save.v1",
        FS.readFile("/save/save.json", { encoding: "utf8" })
      );
      return 1;
    } catch { return 0; }
  }
});
