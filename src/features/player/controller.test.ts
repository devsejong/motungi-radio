import { describe, it, expect, vi } from "vitest";
import {
  PlayerController,
  type Transport,
  type TransportEvents,
} from "./controller";
import type { ResolvedStream, Result } from "../../shared/contracts";
const stream = (stationId: string): Result<ResolvedStream> => ({
  ok: true,
  data: {
    stationId,
    url: "https://example.org/live",
    format: "mp3",
    resolvedAt: "",
  },
});
function setup() {
  let events: TransportEvents | undefined;
  const transport: Transport = {
    stop: vi.fn(),
    setVolume: vi.fn(),
    start: vi.fn((_s, e) => {
      events = e;
    }),
  };
  const resolve = vi.fn(async (id: string, _signal: AbortSignal) => stream(id));
  const player = new PlayerController({ transport, resolve });
  return { player, transport, resolve, events: () => events! };
}
describe("player intent and event state", () => {
  it("restores selection without autoplay; starts at volume 100", () => {
    const s = setup();
    s.player.restore("a");
    expect(s.player.state.status).toBe("stopped");
    expect(s.resolve).not.toHaveBeenCalled();
    expect(s.transport.setVolume).toHaveBeenCalledWith(100);
  });
  it("only actual playing event means playing, even muted", async () => {
    const s = setup();
    s.player.setVolume(0);
    await s.player.select("a");
    expect(s.player.state.status).toBe("loading");
    s.events().playing();
    expect(s.player.state.status).toBe("playing");
  });
  it("last selection wins and stale playing cannot revive old channel", async () => {
    const s = setup();
    let finish!: (r: Result<ResolvedStream>) => void;
    s.resolve.mockImplementationOnce(() => new Promise((r) => (finish = r)));
    const a = s.player.select("a");
    await s.player.select("b");
    const b = s.events();
    finish(stream("a"));
    await a;
    expect(s.transport.start).toHaveBeenCalledTimes(1);
    expect(s.player.state.stationId).toBe("b");
    s.player.stop();
    b.playing();
    expect(s.player.state.status).toBe("stopped");
  });
  it("stop aborts pending resolution and clears media", async () => {
    const s = setup();
    let signal!: AbortSignal;
    s.resolve.mockImplementationOnce((_id, x) => {
      signal = x;
      return new Promise(() => {});
    });
    void s.player.select("a");
    s.player.stop();
    expect(signal.aborted).toBe(true);
    expect(s.transport.stop).toHaveBeenCalled();
    expect(s.player.state.status).toBe("stopped");
  });
  it("network error is explicit and manual retry resolves fresh", async () => {
    const s = setup();
    await s.player.select("a");
    s.events().error({ code: "network", message: "실패", retryable: true });
    expect(s.player.state.status).toBe("error");
    s.events().playing();
    expect(s.player.state.status).toBe("error");
    await s.player.retry();
    expect(s.resolve).toHaveBeenCalledTimes(2);
    expect(s.player.state.stationId).toBe("a");
  });
  it("resume reconnects only with playing intent; stopped stays stopped", async () => {
    const s = setup();
    await s.player.select("a");
    await s.player.resume();
    expect(s.resolve).toHaveBeenCalledTimes(2);
    s.player.stop();
    await s.player.resume();
    expect(s.resolve).toHaveBeenCalledTimes(2);
  });
  it("clamps volume and persists selection/volume only", async () => {
    const persist = vi.fn();
    const s = setup();
    const p = new PlayerController({
      transport: s.transport,
      resolve: s.resolve,
      persist,
    });
    p.setVolume(200);
    await p.select("a");
    expect(s.transport.setVolume).toHaveBeenLastCalledWith(100);
    expect(persist).toHaveBeenCalledWith({ lastStationId: "a" });
  });
});

it("bounds automatic retries and cancels scheduled work on stop or station changes", async () => {
  vi.useFakeTimers();
  try {
    const s = setup();
    const player = new PlayerController({
      transport: s.transport,
      resolve: s.resolve,
      retryDelays: [100, 200, 300],
    });
    const fail = () =>
      s
        .events()
        .error({ code: "network", message: "offline", retryable: true });
    await player.select("a");
    for (const delay of [100, 200, 300]) {
      fail();
      expect(player.state.status).toBe("loading");
      await vi.advanceTimersByTimeAsync(delay);
    }
    fail();
    expect(player.state.status).toBe("error");
    expect(s.resolve).toHaveBeenCalledTimes(4);
    await player.retry();
    fail();
    await player.select("b");
    await vi.advanceTimersByTimeAsync(500);
    expect(s.resolve).toHaveBeenCalledTimes(6);
    fail();
    player.stop();
    await vi.advanceTimersByTimeAsync(500);
    expect(s.resolve).toHaveBeenCalledTimes(6);
  } finally {
    vi.useRealTimers();
  }
});

it("sleep deadline survives channel switches and cancels pending retries even after sleep", async () => {
  vi.useFakeTimers();
  try {
    const s = setup();
    const player = new PlayerController({
      transport: s.transport,
      resolve: s.resolve,
      retryDelays: [3000],
    });
    await player.select("a");
    player.setSleepTimer(15);
    await vi.advanceTimersByTimeAsync(899000);
    await player.select("b");
    s.events().error({ code: "network", message: "offline", retryable: true });
    await vi.advanceTimersByTimeAsync(5000);
    expect(player.state.status).toBe("stopped");
    expect(s.resolve).toHaveBeenCalledTimes(2);
    await player.play();
    player.setSleepTimer(30);
    vi.setSystemTime(Date.now() + 1900000);
    await player.resume();
    expect(s.resolve).toHaveBeenCalledTimes(3);
    expect(player.state.status).toBe("stopped");
    await player.play();
    player.setSleepTimer(15);
    player.setSleepTimer(0);
    s.events().playing();
    await vi.advanceTimersByTimeAsync(900001);
    expect(player.state.status).toBe("playing");
    player.dispose();
  } finally {
    vi.useRealTimers();
  }
});
