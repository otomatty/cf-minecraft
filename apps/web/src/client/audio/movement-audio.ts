interface MovementAudioState {
	grounded: boolean | null;
	peak: number | null;
}

export const initialMovementAudio: MovementAudioState = { grounded: null, peak: null };

export function movementSounds(previous: MovementAudioState, beforeY: number, y: number,
	grounded: boolean, flying: boolean, jump: boolean, wasInWater: boolean, inWater: boolean) {
	const dry = !flying && !wasInWater && !inWater;
	const jumpSound = dry && jump && previous.grounded === true && !grounded && y > beforeY;
	const splash = !flying && !wasInWater && inWater && y < beforeY && (!grounded || previous.grounded === false);
	const drop = dry && grounded && previous.peak !== null ? previous.peak - y : 0;
	const state: MovementAudioState = {
		grounded: flying ? null : grounded,
		peak: flying || inWater || grounded ? null : Math.max(previous.peak ?? -Infinity, wasInWater ? y : beforeY, y),
	};
	return { state, jump: jumpSound, splash, drop };
}
