import { choosePad, NavRepeat, PAD, PadButtons, pickNeighbor, snapshotPad, stickDirection, triggerPressed, type GamepadSettings, type PadLike } from "./gamepad.ts";

interface PadNavigationOptions {
	scope(): Element | null;
	onActivate?(element: HTMLElement): boolean;
	back?(): void;
}

const focusable = 'button, a[href], input:not([type=hidden]), select, textarea, [tabindex]:not([tabindex="-1"])';
const textInputTypes = new Set(["text", "search", "email", "password", "tel", "url", "number"]);

function available(element: HTMLElement): boolean {
	return !element.matches(":disabled") && !element.closest("[inert]") && element.getClientRects().length > 0;
}

function focus(element: HTMLElement): void {
	element.scrollIntoView({ block: "nearest", inline: "nearest" });
	element.focus({ preventScroll: true });
}

function dispatchValueChange(element: HTMLElement): void {
	element.dispatchEvent(new Event("input", { bubbles: true }));
	element.dispatchEvent(new Event("change", { bubbles: true }));
}

export function stepSelect(select: HTMLSelectElement, delta: -1 | 1): void {
	const { options, selectedIndex } = select;
	const start = selectedIndex === -1 && delta === -1 ? options.length : selectedIndex;
	for (let index = start + delta; index >= 0 && index < options.length; index += delta) {
		// :disabled also matches options inside a disabled optgroup.
		if (options[index].matches(":disabled")) continue;
		select.selectedIndex = index;
		dispatchValueChange(select);
		return;
	}
}

export function startPadNavigation(options: PadNavigationOptions) {
	const repeat = new NavRepeat();
	let previousScope: Element | null = null;
	const clearHighlight = (event: Event) => {
		if (event.isTrusted) delete document.documentElement.dataset.padNav;
	};
	document.addEventListener("mousemove", clearHighlight, { capture: true });
	document.addEventListener("keydown", clearHighlight, { capture: true });

	return {
		step(snapshot: ReturnType<typeof snapshotPad>, buttons: PadButtons, nowMs: number): void {
			const scope = options.scope();
			if (scope !== previousScope || !scope) repeat.next(null, nowMs);
			previousScope = scope;
			if (!scope) return;

			const direction = repeat.next(
				buttons.held(PAD.UP) ? "up" : buttons.held(PAD.DOWN) ? "down"
					: buttons.held(PAD.LEFT) ? "left" : buttons.held(PAD.RIGHT) ? "right"
						: stickDirection(snapshot.axes[0], snapshot.axes[1]),
				nowMs,
			);
			const tabOffset = Number(buttons.down(PAD.RB)) - Number(buttons.down(PAD.LB));
			if (!direction && !tabOffset && ![PAD.A, PAD.B, PAD.X, PAD.Y].some(button => buttons.down(button))) return;
			document.documentElement.dataset.padNav = "";

			if (buttons.down(PAD.B)) {
				if (options.back) options.back();
				else {
					const escape = new KeyboardEvent("keydown", { key: "Escape", code: "Escape", bubbles: true, cancelable: true });
					(document.activeElement ?? document.body).dispatchEvent(escape);
					if (!escape.defaultPrevented) Array.from(scope.querySelectorAll<HTMLElement>("[data-pad-back]")).find(available)?.click();
				}
				return;
			}
			if (tabOffset) {
				const tabs = Array.from(scope.querySelectorAll<HTMLElement>("[role=tab]")).filter(available);
				if (tabs.length) {
					const selected = tabs.findIndex(tab => tab.getAttribute("aria-selected") === "true");
					const next = tabs[selected < 0 ? 0 : (selected + tabOffset + tabs.length) % tabs.length];
					next.click();
					focus(next);
					return;
				}
			}

			const elements = Array.from(scope.querySelectorAll<HTMLElement>(focusable)).filter(available);
			const active = elements.find(element => element === document.activeElement);
			if (direction) {
				const horizontal = direction === "left" || direction === "right";
				const delta = direction === "right" ? 1 : -1;
				if (!active) {
					if (elements[0]) focus(elements[0]);
				} else if (horizontal && active instanceof HTMLSelectElement) {
					stepSelect(active, delta);
				} else if (horizontal && active instanceof HTMLInputElement && active.type === "range") {
					const before = active.value;
					if (active.step === "any") active.valueAsNumber += delta;
					else active.stepUp(delta);
					if (active.value !== before) dispatchValueChange(active);
				} else {
					const candidates = elements.filter(element => element !== active);
					const next = pickNeighbor(active.getBoundingClientRect(), candidates.map(element => element.getBoundingClientRect()), direction);
					if (next >= 0) focus(candidates[next]);
				}
			} else if (active) {
				if (buttons.down(PAD.A)) {
					const textEntry = active instanceof HTMLTextAreaElement
						|| (active instanceof HTMLInputElement && textInputTypes.has(active.type));
					if (!options.onActivate?.(active) && !textEntry) active.click();
				} else if (buttons.down(PAD.X)) {
					active.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, button: 2 }));
				} else if (buttons.down(PAD.Y)) {
					active.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, shiftKey: true }));
				}
			}
		},
	};
}

export function padHasInput(pad: PadLike, settings: GamepadSettings, previous: readonly boolean[] = []): boolean {
	const [lx = 0, ly = 0, rx = 0, ry = 0] = pad.axes;
	const deadzone = settings.deadzone / 100;
	return Math.hypot(lx, ly) > deadzone || Math.hypot(rx, ry) > deadzone
		|| pad.buttons.some(({ pressed, value }, index) => index === PAD.LT || index === PAD.RT
			? triggerPressed(value, previous[index] ?? false) : pressed || value >= 0.5);
}

export function chooseActivePad(pads: readonly (PadLike | null)[], preferred: number | null, settings: GamepadSettings, previous: readonly boolean[]): PadLike | null {
	const pad = choosePad(pads, preferred);
	if (!pad || padHasInput(pad, settings, pad.index === preferred ? previous : [])) return pad;
	return choosePad(pads.filter(candidate => candidate && padHasInput(candidate, settings)), preferred) ?? pad;
}

export function runPadNavigationLoop(nav: ReturnType<typeof startPadNavigation>, getSettings: () => GamepadSettings): void {
	const buttons = new PadButtons();
	let index: number | null = null;
	let previous: readonly boolean[] = [];
	function poll(nowMs: number): void {
		const pad = chooseActivePad(navigator.getGamepads?.() ?? [], index, getSettings(), previous);
		if (index !== (pad?.index ?? null)) {
			index = pad?.index ?? null;
			previous = [];
			buttons.reset();
		}
		if (pad) {
			const snapshot = snapshotPad(pad, previous);
			previous = snapshot.buttons;
			buttons.update(previous);
			nav.step(snapshot, buttons, nowMs);
		}
		requestAnimationFrame(poll);
	}
	requestAnimationFrame(poll);
}
