export function sleepTarget(
  clock: boolean,
  hours: number,
  minutes: number,
  now: Date,
) {
  if (
    !Number.isInteger(hours) ||
    hours < 0 ||
    hours > 23 ||
    !Number.isInteger(minutes) ||
    minutes < 0 ||
    minutes > 59
  )
    return null;
  if (!clock) {
    const duration = hours * 60 + minutes;
    return duration ? new Date(now.getTime() + duration * 60000) : null;
  }
  const target = new Date(now);
  target.setHours(hours, minutes, 0, 0);
  if (target <= now) target.setDate(target.getDate() + 1);
  return target;
}

const digits = (n: number) => String(n).padStart(2, "0");
function describe(target: Date, now: Date) {
  return (
    (target.toDateString() === now.toDateString() ? "" : "내일 ") +
    digits(target.getHours()) +
    ":" +
    digits(target.getMinutes()) +
    "에 정지"
  );
}

export function sleepOptions(apply: (deadline: number) => void) {
  const box = document.createElement("section");
  box.className = "sleep-options";
  box.hidden = true;
  box.setAttribute("aria-label", "취침 타이머 설정");
  function button(label: string, action: () => void) {
    const b = document.createElement("button");
    b.type = "button";
    b.textContent = label;
    b.onclick = action;
    return b;
  }
  const presets = document.createElement("div");
  presets.className = "timer-presets";
  for (const minutes of [15, 30, 60, 90]) {
    const preset = button(minutes + "분", () =>
      apply(Date.now() + minutes * 60000),
    );
    preset.setAttribute("aria-label", minutes + "분 후 정지");
    presets.append(preset);
  }
  const cancel = button("해제", () => apply(0));
  cancel.setAttribute("aria-label", "타이머 해제");
  presets.append(cancel);
  const row = document.createElement("div");
  row.className = "timer-entry";
  const modes = document.createElement("div");
  modes.className = "timer-modes";
  let clock = false;
  const duration = button("일정 시간 후", () => switchMode(false));
  const at = button("시각 지정", () => switchMode(true));
  modes.append(duration, at);
  const status = document.createElement("div");
  status.className = "timer-status";
  status.setAttribute("role", "status");
  const fields = document.createElement("div");
  fields.className = "timer-fields";
  function field(max: number) {
    const input = document.createElement("input");
    input.type = "text";
    input.inputMode = "numeric";
    input.maxLength = 2;
    input.onfocus = () => input.select();
    input.oninput = () => {
      input.value = input.value.replace(/[^0-9]/g, "");
      refresh();
    };
    input.onblur = () => {
      if (input.value) input.value = input.value.padStart(2, "0");
    };
    function change(step: number) {
      input.value = digits((Number(input.value) + step + max + 1) % (max + 1));
      refresh();
    }
    input.addEventListener(
      "wheel",
      (e) => {
        if (!e.deltaY) return;
        e.preventDefault();
        change(e.deltaY > 0 ? -1 : 1);
      },
      { passive: false },
    );
    input.onkeydown = (e) => {
      if (e.key === "Enter") confirm.click();
      if (e.key === "ArrowUp" || e.key === "ArrowDown") {
        e.preventDefault();
        change(e.key === "ArrowUp" ? 1 : -1);
      }
    };
    return input;
  }
  const hours = field(23),
    minutes = field(59);
  minutes.setAttribute("aria-label", "분");
  fields.append(hours, ":", minutes);
  const confirm = button("설정", () => {
    const target = refresh();
    if (target) apply(target.getTime());
  });
  confirm.className = "timer-apply";
  function refresh() {
    const now = new Date();
    const target = sleepTarget(
      clock,
      parseInt(hours.value, 10),
      parseInt(minutes.value, 10),
      now,
    );
    confirm.disabled = !target;
    confirm.classList.toggle(
      "tomorrow",
      !!target && target.toDateString() !== now.toDateString(),
    );
    status.textContent = target
      ? describe(target, now)
      : clock
        ? "00:00~23:59 입력"
        : "00:01~23:59 입력";
    confirm.title = status.textContent;
    confirm.setAttribute("aria-label", "타이머 설정 · " + status.textContent);
    return target;
  }
  function switchMode(useClock: boolean) {
    if (useClock !== clock) select(useClock, refresh()?.getTime() ?? 0);
  }
  function select(useClock: boolean, active: number) {
    clock = useClock;
    duration.setAttribute("aria-pressed", String(!clock));
    at.setAttribute("aria-pressed", String(clock));
    const now = Date.now();
    const target = new Date(active > now ? active : now + 30 * 60000);
    const left = Math.ceil((target.getTime() - now) / 60000);
    hours.setAttribute("aria-label", clock ? "시 (24시간제)" : "시간");
    hours.value = digits(clock ? target.getHours() : Math.floor(left / 60));
    minutes.value = digits(clock ? target.getMinutes() : left % 60);
    refresh();
  }
  row.append(modes, fields, confirm);
  box.append(status, presets, row);
  return {
    box,
    open(deadline: number) {
      select(deadline > Date.now() + 1439 * 60000, deadline);
      presets.querySelector("button")?.focus({ preventScroll: true });
    },
    update(deadline: number) {
      cancel.disabled = !deadline;
      if (!box.hidden) refresh();
    },
  };
}
