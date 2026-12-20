/** Install only supported actions. Some WebViews expose a partial Media Session API. */
export function bindMediaKeys(
  handlers: Partial<Record<MediaSessionAction | "toggle", () => void>>,
  session = navigator.mediaSession,
) {
  const registered: MediaSessionAction[] = [];
  if (session) {
    for (const action of Object.keys(handlers) as (keyof typeof handlers)[]) {
      if (action === "toggle") continue;
      try {
        session.setActionHandler(action, handlers[action]!);
        registered.push(action);
      } catch {
        /* Unsupported action in this WebView. */
      }
    }
  }
  // Some desktop WebViews deliver media keys as keyboard events only.
  const keys = new Map([
    ["MediaPlayPause", handlers.toggle],
    ["MediaPlay", handlers.play],
    ["MediaPause", handlers.pause],
    ["MediaStop", handlers.stop],
    ["MediaTrackNext", handlers.nexttrack],
    ["MediaTrackPrevious", handlers.previoustrack],
  ]);
  const onKey = (event: KeyboardEvent) => {
    const handler = keys.get(event.key);
    if (!handler || event.defaultPrevented) return;
    event.preventDefault();
    if (!event.repeat) handler();
  };
  window.addEventListener("keydown", onKey);
  let last = "";
  return {
    update(station: string, title: string, playing: boolean) {
      if (!session) return;
      const key = JSON.stringify([station, title, playing]);
      if (last === key) return;
      last = key;
      try {
        session.playbackState = playing ? "playing" : "paused";
        if (typeof MediaMetadata !== "undefined")
          session.metadata = station
            ? new MediaMetadata({
                title: title || station,
                artist: station,
                album: "모퉁이 라디오",
              })
            : null;
      } catch {
        /* Playback remains independent of OS controls. */
      }
    },
    dispose() {
      window.removeEventListener("keydown", onKey);
      for (const action of registered) {
        try {
          session.setActionHandler(action, null);
        } catch {
          /* WebView closing. */
        }
      }
      if (session) {
        try {
          session.metadata = null;
          session.playbackState = "none";
        } catch {
          /* WebView closing. */
        }
      }
    },
  };
}
