import { DEFAULT_VOLUMES, VOLUME_CONTROLS, type Volumes } from "./audio/events.ts";
import { defaultGamepadSettings, validGamepadSettings, type GamepadSettings } from "./gamepad.ts";
import { DEFAULT_BRIGHTNESS } from "./sky.ts";

/** Input preferences and key policy, independent of browser/DOM globals. */
export const ACTIONS = ["forward", "backward", "left", "right", "up", "down", "sprint", "fullscreen", "inventory", "drop", "chat", "camera"] as const;
export type Action = typeof ACTIONS[number];
export interface InputSettings {
	keys: Record<Action, string>;
	sensitivity: number; // Percent: 0..200, mapped to the game's 0..1 range.
	fov: number;
	brightness: number; // Percent: 0..100.
	audio: Volumes;
	gamepad: GamepadSettings;
}
export const SETTINGS_KEY = "cf-minecraft.input-settings.v1";
const LEGACY_SETTINGS_KEY = "maincraft.input-settings.v1";
export function defaultSettings(): InputSettings {
	return {
		keys: { forward: "KeyW", backward: "KeyS", left: "KeyA", right: "KeyD", up: "Space", down: "ShiftLeft", sprint: "KeyR", fullscreen: "KeyF", inventory: "KeyE", drop: "KeyQ", chat: "KeyT", camera: "KeyV" },
		sensitivity: 100,
		fov: 70,
		brightness: DEFAULT_BRIGHTNESS,
		audio: { ...DEFAULT_VOLUMES },
		gamepad: defaultGamepadSettings(),
	};
}
/** Treat the two physical keys of each modifier as one binding. */
function normalizedKey(code: string): string {
	return code.replace(/^(Shift|Control|Alt|Meta)(Left|Right)$/, "$1Left");
}
export function matchesKey(code: string, assigned: string): boolean {
	return normalizedKey(code) === normalizedKey(assigned);
}
/** Enter and NumpadEnter both report key "Enter", so either binding blocks the unlabeled shortcut. */
export function implicitEnterOpensChat(keys: Record<Action, string>): boolean {
	return !ACTIONS.some(action => action !== "chat" && (matchesKey(keys[action], "Enter") || matchesKey(keys[action], "NumpadEnter")));
}
/** Check the slash bindings and preserve the digit shortcuts for the hotbar. */
export function implicitSlashOpensChat(keys: Record<Action, string>, code = "Slash"): boolean {
	return !/^Digit[1-9]$/.test(code)
		&& !ACTIONS.some(action => action !== "chat" && ["Slash", "NumpadDivide", code].includes(keys[action]));
}
export function keyOpensChat(keys: Record<Action, string>, code: string, key: string): boolean {
	return matchesKey(code, keys.chat)
		|| (key === "Enter" && implicitEnterOpensChat(keys))
		|| (key === "/" && implicitSlashOpensChat(keys, code));
}
export function duplicateKeys(keys: Record<Action, string>): string[] {
	return [...new Set(ACTIONS.map(action => keys[action]).filter(code => typeof code === "string").map(normalizedKey).filter((code, i, codes) => codes.indexOf(code) !== i))];
}
/** Check both runtime key maps, including the sprint fallback when lock is unavailable. */
export function effectiveKeyConflicts(settings: InputSettings): string[] {
	return [...new Set([false, true].flatMap(active => duplicateKeys({ ...settings.keys, sprint: sprintKey(settings, active) })))];
}
/** Standard physical key codes; Escape is deliberately never requested by Keyboard Lock. */
export const LOCKABLE_CODES = [
	...Array.from({ length: 26 }, (_, i) => `Key${String.fromCharCode(65 + i)}`),
	...Array.from({ length: 10 }, (_, i) => `Digit${i}`),
	...Array.from({ length: 10 }, (_, i) => `Numpad${i}`),
	...Array.from({ length: 24 }, (_, i) => `F${i + 1}`),
	"ControlLeft", "ControlRight", "ShiftLeft", "ShiftRight", "AltLeft", "AltRight", "MetaLeft", "MetaRight",
	"Space", "Tab", "Enter", "Backspace", "Delete", "Insert", "Home", "End", "PageUp", "PageDown",
	"ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "CapsLock", "NumLock", "ScrollLock", "Pause", "PrintScreen",
	"Backquote", "Minus", "Equal", "BracketLeft", "BracketRight", "Backslash", "Semicolon", "Quote", "Comma", "Period", "Slash",
	"IntlBackslash", "IntlRo", "IntlYen", "Convert", "NonConvert", "KanaMode", "Lang1", "Lang2", "Lang3", "Lang4", "Lang5",
	"NumpadAdd", "NumpadSubtract", "NumpadMultiply", "NumpadDivide", "NumpadDecimal", "NumpadEnter", "NumpadEqual", "NumpadComma", "ContextMenu",
];
export function validKey(code: unknown): code is string {
	return typeof code === "string" && LOCKABLE_CODES.includes(code) && !["F3", "F8", "F11"].includes(code);
}
interface StorageReader { getItem(key: string): string | null }
interface StorageWriter { setItem(key: string, value: string): void }
interface StorageRemover { removeItem(key: string): void }
export function loadSettings(storage: StorageReader & StorageWriter & StorageRemover): InputSettings {
	try {
		const current = storage.getItem(SETTINGS_KEY);
		const value = JSON.parse((current === null ? storage.getItem(LEGACY_SETTINGS_KEY) : current) ?? "null");
		let migratedF3 = false;
		if (value && typeof value === "object" && value.keys && typeof value.keys === "object") {
			const defaults = defaultSettings().keys;
			for (const action of ACTIONS) {
				if (value.keys[action] !== "F3") continue;
				const replacement = [defaults[action], ...LOCKABLE_CODES].find(code => validKey(code)
					&& effectiveKeyConflicts({ ...value, keys: { ...value.keys, [action]: code } }).length === 0);
				if (!replacement) continue;
				value.keys[action] = replacement;
				migratedF3 = true;
			}
		}
		if (!value || !value.keys || !ACTIONS.filter(action => action !== "inventory" && action !== "drop" && action !== "chat" && action !== "camera").every(action => validKey(value.keys[action]))
			|| !Number.isFinite(value.sensitivity) || value.sensitivity < 0 || value.sensitivity > 200
			|| !Number.isFinite(value.fov) || value.fov < 30 || value.fov > 110) return defaultSettings();
		const missingDrop = !Object.hasOwn(value.keys, "drop");
		if (missingDrop) value.keys.drop = ["KeyQ", ...LOCKABLE_CODES].find(code => validKey(code) && !Object.values(value.keys).some(key => typeof key === "string" && matchesKey(code, key)));
		const missingInventory = !Object.hasOwn(value.keys, "inventory");
		if (missingInventory) {
			// Check both sprint maps as well as assigned keys before choosing a default.
			value.keys.inventory = ["KeyE", "KeyI", "KeyB", "KeyC", ...LOCKABLE_CODES].find(code => validKey(code)
				&& effectiveKeyConflicts({ ...value, keys: { ...value.keys, inventory: code } }).length === 0);
		}
		const missingChat = !Object.hasOwn(value.keys, "chat");
		if (missingChat) {
			value.keys.chat = ["KeyT", ...LOCKABLE_CODES].find(code => validKey(code)
				&& effectiveKeyConflicts({ ...value, keys: { ...value.keys, chat: code } }).length === 0);
		}
		const missingCamera = !Object.hasOwn(value.keys, "camera");
		if (missingCamera) {
			value.keys.camera = ["KeyV", ...LOCKABLE_CODES].find(code => validKey(code)
				&& effectiveKeyConflicts({ ...value, keys: { ...value.keys, camera: code } }).length === 0);
		}
		if (!validKey(value.keys.camera) || !validKey(value.keys.chat) || !validKey(value.keys.drop) || !validKey(value.keys.inventory) || duplicateKeys(value.keys).length > 0 || effectiveKeyConflicts(value).length > 0) return defaultSettings();
		const audio = { ...DEFAULT_VOLUMES };
		for (const channel of VOLUME_CONTROLS) {
			const volume = value.audio?.[channel];
			if (Number.isFinite(volume) && volume >= 0 && volume <= 100) audio[channel] = volume;
		}
		const missingGamepad = !Object.hasOwn(value, "gamepad");
		const gamepad = validGamepadSettings(value.gamepad) ? value.gamepad : defaultGamepadSettings();
		const brightness = Number.isFinite(value.brightness) && value.brightness >= 0 && value.brightness <= 100 ? value.brightness : DEFAULT_BRIGHTNESS;
		const settings: InputSettings = { keys: Object.fromEntries(ACTIONS.map(action => [action, value.keys[action]])) as Record<Action, string>, sensitivity: value.sensitivity, fov: value.fov, brightness, audio, gamepad };
		if (current === null || missingInventory || missingDrop || missingChat || missingGamepad || missingCamera || migratedF3) {
			try {
				storage.setItem(SETTINGS_KEY, JSON.stringify(settings));
				if (current === null) storage.removeItem(LEGACY_SETTINGS_KEY);
			} catch { /* Keep the loaded preferences even if migration cannot be persisted. */ }
		}
		return settings;
	} catch {
		return defaultSettings();
	}
}
export function saveSettings(storage: StorageWriter, settings: InputSettings): boolean {
	try {
		storage.setItem(SETTINGS_KEY, JSON.stringify(settings));
		return true;
	} catch {
		return false;
	}
}
export function mouseDegrees(percent: number): number {
	const sensitivity = Math.max(0, Math.min(200, percent)) / 200;
	const f = sensitivity * 0.6 + 0.2;
	return f * f * f * 8.0 * 0.15;
}
/** Ctrl sprint is safe only after Keyboard Lock actually succeeds. */
export function sprintKey(settings: InputSettings, keyboardLocked: boolean): string {
	const code = settings.keys.sprint;
	if (code === "ControlLeft" || code === "ControlRight") return keyboardLocked ? code : "KeyR";
	return code === "KeyR" && keyboardLocked ? "ControlLeft" : code;
}

/** Short, readable labels for physical keyboard codes. */
export function keyLabel(code: string): string {
	if (/^Key[A-Z]$/.test(code)) return code.slice(3);
	if (/^Digit[0-9]$/.test(code)) return code.slice(5);
	const labels: Record<string, string> = {
		Space: "Space", ShiftLeft: "Shift", ShiftRight: "Shift", ControlLeft: "Ctrl", AltLeft: "Alt",
		ArrowUp: "↑", ArrowDown: "↓", ArrowLeft: "←", ArrowRight: "→", Slash: "/",
	};
	return Object.hasOwn(labels, code) ? labels[code] : code;
}
