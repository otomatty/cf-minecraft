export const PAD = { A: 0, B: 1, X: 2, Y: 3, LB: 4, RB: 5, LT: 6, RT: 7, BACK: 8, START: 9, L3: 10, R3: 11, UP: 12, DOWN: 13, LEFT: 14, RIGHT: 15 } as const;

export const PAD_ACTIONS: Readonly<Record<keyof typeof PAD_ACTION_LABELS, readonly number[]>> = {
	jump: [PAD.A],
	sneak: [PAD.B],
	pick: [PAD.X],
	inventory: [PAD.Y],
	hotbarPrev: [PAD.LB, PAD.LEFT],
	hotbarNext: [PAD.RB, PAD.RIGHT],
	use: [PAD.LT],
	attack: [PAD.RT],
	view: [PAD.BACK],
	menu: [PAD.START],
	sprint: [PAD.L3],
	chat: [PAD.UP],
	drop: [PAD.DOWN],
};

export const PAD_ACTION_LABELS = {
	jump: "ジャンプ / 上昇（2 回押しで飛行切替）",
	sneak: "スニーク / 下降（押している間）",
	pick: "見ているブロックを持つ",
	inventory: "インベントリ / ブロック一覧",
	hotbarPrev: "ホットバーの前のスロット",
	hotbarNext: "ホットバーの次のスロット",
	use: "置く・使う（長押しで繰り返し）",
	attack: "壊す・攻撃（長押しで掘り続ける）",
	view: "視点の切り替え（予約）",
	menu: "メニュー",
	sprint: "ダッシュ（移動をやめると解除）",
	chat: "チャット",
	drop: "アイテムを捨てる",
} as const;

const BUTTON_LABELS = [
	"A", "B", "X", "Y", "LB", "RB", "LT", "RT", "View", "Menu",
	"L スティック押し込み", "R スティック押し込み", "十字 ↑", "十字 ↓", "十字 ←", "十字 →",
] as const;

export function padButtonLabel(index: number): string {
	return BUTTON_LABELS[index] ?? `ボタン ${index}`;
}

export interface GamepadSettings {
	lookSpeed: number; // Percent: 100 gives 180 degrees per second at full tilt.
	invertY: boolean;
	deadzone: number; // Percent of full tilt.
}

export function defaultGamepadSettings(): GamepadSettings {
	return { lookSpeed: 100, invertY: false, deadzone: 15 };
}

export function validGamepadSettings(value: unknown): value is GamepadSettings {
	if (typeof value !== "object" || value === null) return false;
	const { lookSpeed, invertY, deadzone } = value as Partial<GamepadSettings>;
	return typeof lookSpeed === "number" && lookSpeed >= 25 && lookSpeed <= 300
		&& typeof invertY === "boolean"
		&& typeof deadzone === "number" && deadzone >= 5 && deadzone <= 40;
}

function clamp(value: number, min: number, max: number): number {
	return Math.min(max, Math.max(min, Number.isNaN(value) ? 0 : value));
}

export function radialDeadzone(x: number, y: number, deadzonePercent: number): [number, number] {
	x = clamp(x, -1, 1);
	y = clamp(y, -1, 1);
	const length = Math.hypot(x, y);
	const deadzone = clamp(deadzonePercent, 0, 100) / 100;
	if (length <= deadzone || deadzone === 1) return [0, 0];
	const scaledLength = Math.min(1, (length - deadzone) / (1 - deadzone));
	const scaledX = (x / length) * scaledLength;
	const scaledY = (y / length) * scaledLength;
	// Keep rounding from pushing the vector past unit length.
	if (Math.hypot(scaledX, scaledY) > 1) {
		return [scaledX * (1 - Number.EPSILON), scaledY * (1 - Number.EPSILON)];
	}
	return [scaledX, scaledY];
}

export function stickToMove(x: number, y: number, deadzonePercent: number): { forward: number; strafe: number } {
	const [strafe, vertical] = radialDeadzone(x, y, deadzonePercent);
	return { forward: -vertical || 0, strafe: strafe || 0 };
}

export function lookDelta(x: number, y: number, dtSeconds: number, settings: GamepadSettings): { yaw: number; pitch: number } {
	const [horizontal, vertical] = radialDeadzone(x, y, settings.deadzone);
	const length = Math.hypot(horizontal, vertical);
	const degrees = 180 * (settings.lookSpeed / 100) * clamp(dtSeconds, 0, 0.1);
	// The vector already carries one factor of length.
	const scale = length * degrees;
	return { yaw: horizontal * scale || 0, pitch: vertical * scale * (settings.invertY ? -1 : 1) || 0 };
}

export function triggerPressed(value: number, wasPressed: boolean): boolean {
	return value >= (wasPressed ? 0.3 : 0.5);
}

export class PadButtons {
	private previous: readonly boolean[] = [];
	private current: readonly boolean[] = [];

	update(pressed: readonly boolean[]): void {
		this.previous = this.current;
		this.current = [...pressed];
	}

	down(i: number): boolean {
		return this.held(i) && !this.previous[i];
	}

	up(i: number): boolean {
		return this.previous[i] === true && !this.held(i);
	}

	held(i: number): boolean {
		return this.current[i] === true;
	}

	reset(): void {
		this.previous = [];
		this.current = [];
	}
}

interface PadInputs {
	buttons: readonly { pressed: boolean; value: number }[];
	axes: readonly number[];
}

export interface PadLike extends PadInputs {
	index: number;
	connected: boolean;
	mapping: string;
}

export function snapshotPad(pad: PadInputs, previous: readonly boolean[]): { buttons: boolean[]; axes: [number, number, number, number] } {
	const buttons = Array.from({ length: 17 }, (_, index) => {
		const button = pad.buttons[index];
		if (!button) return false;
		if (index === PAD.LT || index === PAD.RT) return triggerPressed(button.value, previous[index] ?? false);
		return button.pressed || button.value >= 0.5;
	});
	const [leftX = 0, leftY = 0, rightX = 0, rightY = 0] = pad.axes;
	return { buttons, axes: [leftX, leftY, rightX, rightY] };
}

export function choosePad(pads: readonly (PadLike | null)[], preferredIndex: number | null): PadLike | null {
	let fallback: PadLike | null = null;
	for (const pad of pads) {
		if (!pad?.connected || pad.mapping !== "standard") continue;
		if (pad.index === preferredIndex) return pad;
		fallback ??= pad;
	}
	return fallback;
}

export type NavDirection = "up" | "down" | "left" | "right";

export function stickDirection(x: number, y: number, threshold = 0.5): NavDirection | null {
	const horizontal = Math.abs(x);
	const vertical = Math.abs(y);
	if (horizontal < threshold && vertical < threshold) return null;
	if (horizontal >= vertical) return x < 0 ? "left" : "right";
	return y < 0 ? "up" : "down";
}

const NAV_REPEAT_INTERVAL_MS = 120;

export class NavRepeat {
	private direction: NavDirection | null = null;
	private repeatAt = 0;

	next(direction: NavDirection | null, nowMs: number): NavDirection | null {
		if (direction === null) {
			this.direction = null;
			return null;
		}
		if (direction !== this.direction) {
			this.direction = direction;
			this.repeatAt = nowMs + 350;
			return direction;
		}
		if (nowMs < this.repeatAt) return null;
		const elapsedIntervals = Math.floor((nowMs - this.repeatAt) / NAV_REPEAT_INTERVAL_MS);
		this.repeatAt += (elapsedIntervals + 1) * NAV_REPEAT_INTERVAL_MS;
		return direction;
	}
}

export interface Rect {
	left: number;
	top: number;
	right: number;
	bottom: number;
}

export function pickNeighbor(from: Rect, candidates: readonly Rect[], direction: NavDirection): number {
	const horizontal = direction === "left" || direction === "right";
	const sign = direction === "left" || direction === "up" ? -1 : 1;
	const fromX = (from.left + from.right) / 2;
	const fromY = (from.top + from.bottom) / 2;
	let bestIndex = -1;
	let bestScore = Infinity;
	for (const [index, candidate] of candidates.entries()) {
		const dx = (candidate.left + candidate.right) / 2 - fromX;
		const dy = (candidate.top + candidate.bottom) / 2 - fromY;
		const distance = (horizontal ? dx : dy) * sign;
		if (distance <= 1) continue;
		const overlaps = horizontal
			? candidate.top < from.bottom && from.top < candidate.bottom
			: candidate.left < from.right && from.left < candidate.right;
		const offset = overlaps ? 0 : Math.abs(horizontal ? dy : dx);
		const score = distance + offset * 2;
		if (score < bestScore) {
			bestIndex = index;
			bestScore = score;
		}
	}
	return bestIndex;
}
