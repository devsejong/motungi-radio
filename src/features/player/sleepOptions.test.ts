// @vitest-environment jsdom
import { expect, it, vi } from "vitest";
import { sleepOptions, sleepTarget } from "./sleepOptions";

it("keeps elapsed minutes precise and rolls an earlier clock time to tomorrow", () => {
  const now = new Date(2026, 11, 31, 23, 50, 35);
  expect(sleepTarget(false, 1, 20, now)).toEqual(
    new Date(2027, 0, 1, 1, 10, 35),
  );
  expect(sleepTarget(true, 0, 0, now)).toEqual(new Date(2027, 0, 1));
  expect(sleepTarget(true, 23, 55, now)).toEqual(
    new Date(2026, 11, 31, 23, 55),
  );
  expect(sleepTarget(false, 0, 0, now)).toBeNull();
  expect(sleepTarget(true, 24, 0, now)).toBeNull();
  expect(sleepTarget(false, 0, 60, now)).toBeNull();
});

it("leaves the timer alone while editing and applies the chosen time on Enter", () => {
  vi.useFakeTimers();
  try {
    const now = new Date(2026, 3, 2, 21, 10, 40);
    vi.setSystemTime(now);
    const apply = vi.fn();
    const panel = sleepOptions(apply);
    panel.open(0);
    const [hours, minutes] = panel.box.querySelectorAll("input");
    minutes.value = "00";
    minutes.dispatchEvent(new Event("input"));
    expect(
      panel.box.querySelector<HTMLButtonElement>(".timer-apply")!.disabled,
    ).toBe(true);
    hours.dispatchEvent(new WheelEvent("wheel", { deltaY: -1 }));
    minutes.value = "20";
    minutes.dispatchEvent(new Event("input"));
    expect(apply).not.toHaveBeenCalled();
    minutes.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter" }));
    expect(apply).toHaveBeenCalledWith(now.getTime() + 80 * 60000);
    panel.box
      .querySelector<HTMLButtonElement>(".timer-modes button:last-child")!
      .click();
    hours.value = "01";
    minutes.value = "25";
    minutes.dispatchEvent(new Event("input"));
    expect(panel.box.textContent).toContain("내일 01:25");
    minutes.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter" }));
    expect(apply).toHaveBeenLastCalledWith(
      new Date(2026, 3, 3, 1, 25).getTime(),
    );
  } finally {
    vi.useRealTimers();
  }
});
