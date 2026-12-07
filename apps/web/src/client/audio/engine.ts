import { DEFAULT_VOLUMES, distanceGain, effectKindGain, soundGain, spatialSound, voicesToStop,
	type Sound, type SynthesizedSound, type Volumes } from "./events.ts";
import { noiseBuffer, playEffect } from "./effects.ts";
import { decodeFsb } from "./fsb.ts";
import { createMusic, musicPlan } from "./music.ts";
import { packSoundEvent, rainPackEvent } from "./pack-events.ts";
import { chooseSound, playbackPcm, type PackSounds } from "./pack-sounds.ts";
import { celestialAngle } from "../sky.ts";
import type { Vec3 } from "../math.ts";

interface Graph {
	context: AudioContext;
	output: GainNode;
	effects: GainNode;
	music: GainNode;
	noise: AudioBuffer;
}
interface Track {
	plan: ReturnType<typeof musicPlan>;
	graph: ReturnType<typeof createMusic>;
	start: number;
	nextNote: number;
}
interface RainLoop {
	source: AudioBufferSourceNode;
	filter: BiquadFilterNode | null;
	gain: GainNode;
	level: number;
}

type Voice = ReturnType<typeof playEffect>;

function synthesizedFallback(sound: Sound): SynthesizedSound | null {
	switch (sound.kind) {
		case "lavaPop": case "lavaAmbient": case "waterAmbient": case "fire": case "cave": return null;
		case "villagerYes": return null;
		case "fizz": return { kind: "place", material: "stone" };
		default: return sound;
	}
}

function playSample(context: AudioContext, destination: AudioNode, buffer: AudioBuffer,
	gain: number, pitch: number, pan: number, onEnd: (voice: Voice) => void): Voice {
	const source = context.createBufferSource();
	source.buffer = buffer;
	source.playbackRate.value = pitch;
	const volume = context.createGain();
	volume.gain.value = gain;
	source.connect(volume);
	const stereo = pan && typeof context.createStereoPanner === "function" ? context.createStereoPanner() : null;
	if (stereo) {
		stereo.pan.value = pan;
		volume.connect(stereo).connect(destination);
	} else volume.connect(destination);

	let stopped = false;
	const finish = () => {
		stopped = true;
		source.onended = null;
		source.disconnect();
		volume.disconnect();
		stereo?.disconnect();
		onEnd(voice);
	};
	const voice = {
		stop() {
			if (stopped) return;
			source.stop();
			finish();
		},
	};
	source.onended = finish;
	try {
		source.start();
		return voice;
	} catch (error) {
		finish();
		throw error;
	}
}

export class GameAudio {
	private graph: Graph | null = null;
	private unavailable = typeof globalThis.AudioContext !== "function";
	private visible = true;
	private resuming: Promise<void> | null = null;
	private pendingClick = false;
	private volumes: Volumes = { ...DEFAULT_VOLUMES };
	private voices = new Set<Voice>();
	private counts: Partial<Record<Sound["kind"], number>> = {};
	private packSounds?: PackSounds;
	private sampleBuffers = new WeakMap<Uint8Array, AudioBuffer | null>();
	private packPlayed = 0;
	private synthesizedPlayed = 0;
	private track: Track | null = null;
	private nextTrack = 0;
	private rain: RainLoop | null = null;
	private rainLevel = 0;
	private camera: { x: number; y: number; z: number; yaw: number };

	constructor(camera: GameAudio["camera"], sounds?: PackSounds) {
		this.camera = camera;
		this.packSounds = sounds;
	}

	setPackSounds(sounds?: PackSounds): void {
		if (this.packSounds === sounds) return;
		this.packSounds = sounds;
		this.sampleBuffers = new WeakMap();
		try {
			this.stopRain();
			this.syncRain();
		} catch (error) {
			this.disable(error);
		}
	}

	hasPackSound(sound: Sound): boolean {
		const event = packSoundEvent(sound);
		return event !== null && (this.packSounds?.get(event)?.some(({ bytes }) => this.sampleBuffers.get(bytes) !== null) ?? false);
	}

	private sample(context: AudioContext, event: string | null) {
		const variants = event === null ? undefined : this.packSounds?.get(event);
		if (!variants) return;
		const variant = chooseSound(variants.filter(({ bytes }) => this.sampleBuffers.get(bytes) !== null), Math.random());
		if (!variant) return;
		let buffer = this.sampleBuffers.get(variant.bytes);
		if (!buffer) {
			try {
				const pcm = playbackPcm(decodeFsb(variant.bytes));
				const decoded = context.createBuffer(pcm.channels.length, pcm.length, pcm.sampleRate);
				pcm.channels.forEach((channel, i) => decoded.copyToChannel(channel, i));
				buffer = decoded;
				this.sampleBuffers.set(variant.bytes, buffer);
			} catch {
				this.sampleBuffers.set(variant.bytes, null);
				return;
			}
		}
		return { variant, buffer };
	}

	/** Retry directly from a trusted user gesture if autoplay blocks activation. */
	activate(click: boolean): void {
		if (!this.visible || this.unavailable) return;
		try {
			if (!this.graph) {
				const context = new AudioContext();
				try {
					const output = context.createGain();
					const effects = context.createGain();
					const music = context.createGain();
					const noise = noiseBuffer(context);
					effects.connect(output);
					music.connect(output);
					output.connect(context.destination);
					this.graph = { context, output, effects, music, noise };
					this.updateVolumes(this.volumes);
				} catch (error) {
					void context.close().catch(() => {});
					throw error;
				}
			}
			if (this.graph.context.state === "running") {
				this.syncRain();
				if (click) this.play({ kind: "click" });
			} else {
				this.pendingClick ||= click;
				this.resume();
			}
		} catch (error) {
			this.disable(error);
		}
	}

	private resume(): void {
		const graph = this.graph;
		if (!graph || this.unavailable) return;
		try {
			const request = graph.context.resume().then(() => {
				if (this.resuming !== request) return;
				this.syncRain();
				if (this.pendingClick) {
					this.pendingClick = false;
					this.play({ kind: "click" });
				}
			}).catch(error => {
				if (this.resuming === request && !(error instanceof DOMException && error.name === "NotAllowedError")) {
					this.disable(error);
				}
			}).finally(() => {
				if (this.resuming === request) this.resuming = null;
			});
			this.resuming = request;
		} catch (error) {
			this.disable(error);
		}
	}

	setVisible(visible: boolean): void {
		if (visible === this.visible) return;
		this.visible = visible;
		const graph = this.graph;
		if (!graph || this.unavailable) return;
		try {
			graph.output.gain.value = visible ? 1 : 0;
			if (visible) {
				// Queue a new resume after any suspend already requested by pagehide.
				this.resume();
			} else {
				for (const voice of this.voices) voice.stop();
				void graph.context.suspend().catch(error => {
					if (graph.context.state === "closed") this.disable(error);
				});
			}
		} catch (error) {
			this.disable(error);
		}
	}

	updateVolumes(volumes: Volumes): void {
		this.volumes = { ...volumes };
		if (!this.graph || this.unavailable) return;
		try {
			this.graph.effects.gain.value = soundGain(volumes, "effects");
			this.graph.music.gain.value = soundGain(volumes, "music");
			this.syncRain();
			if (this.graph.music.gain.value === 0) {
				this.stopTrack();
				this.nextTrack = 0;
			}
		} catch (error) {
			this.disable(error);
		}
	}

	updateRain(level: number): void {
		this.rainLevel = Math.max(0, Math.min(1, level));
		try {
			this.syncRain();
		} catch (error) {
			this.disable(error);
		}
	}

	private syncRain(): void {
		const graph = this.graph;
		if (!graph || this.state() !== "running") return;
		const { context, effects, noise } = graph;
		if (!this.rain) {
			if (this.rainLevel === 0 || effects.gain.value === 0) return;
			const sample = this.sample(context, rainPackEvent);
			const source = context.createBufferSource();
			source.buffer = sample?.buffer ?? noise;
			if (sample) source.playbackRate.value = sample.variant.pitch;
			source.loop = true;
			const filter = sample ? null : context.createBiquadFilter();
			const gain = context.createGain();
			gain.gain.value = 0;
			this.rain = { source, filter, gain, level: 0 };
			if (filter) {
				filter.type = "bandpass";
				filter.frequency.value = 2400;
				source.connect(filter);
				filter.connect(gain);
			} else source.connect(gain);
			gain.connect(effects);
			source.start();
			if (sample) this.packPlayed++;
			else this.synthesizedPlayed++;
		}
		if (this.rain.level !== this.rainLevel) {
			this.rain.gain.gain.setTargetAtTime(0.22 * this.rainLevel, context.currentTime, 0.12);
			this.rain.level = this.rainLevel;
		}
	}

	play(sound: Sound, source?: Vec3): void {
		const graph = this.graph;
		if (!graph || this.state() !== "running" || graph.effects.gain.value === 0) return;
		const { distance, pan } = source ? spatialSound(this.camera, source) : { distance: 0, pan: 0 };
		const gain = distanceGain(distance);
		if (gain === 0) return;
		try {
			let sample = this.sample(graph.context, packSoundEvent(sound));
			const fallback = sample ? null : synthesizedFallback(sound);
			if (!sample && !fallback) return;
			if (fallback && sound.kind === "fizz") {
				sound = fallback;
				sample = this.sample(graph.context, packSoundEvent(fallback));
			}
			let remaining = voicesToStop(this.voices.size);
			for (const voice of this.voices) {
				if (remaining-- <= 0) break;
				voice.stop();
			}
			const onEnd = (ended: Voice) => this.voices.delete(ended);
			const voice = sample
				? playSample(graph.context, graph.effects, sample.buffer, gain * effectKindGain(sound.kind) * sample.variant.volume,
					sample.variant.pitch, pan, onEnd)
				: fallback && playEffect(graph.context, graph.effects, graph.noise, fallback, gain, pan, onEnd);
			if (!voice) return;
			this.voices.add(voice);
			if (sample) this.packPlayed++;
			else this.synthesizedPlayed++;
			this.counts[sound.kind] = (this.counts[sound.kind] ?? 0) + 1;
		} catch (error) {
			this.disable(error);
		}
	}

	updateMusic(dayTime: number): void {
		const graph = this.graph;
		if (!graph || this.state() !== "running" || graph.music.gain.value === 0) return;
		const now = graph.context.currentTime;
		try {
			if (this.track && now >= this.track.start + this.track.plan.duration) this.stopTrack();
			if (!this.track && now >= this.nextTrack) {
				const plan = musicPlan(Math.cos(celestialAngle(dayTime) * 2 * Math.PI) < 0, Math.random);
				const start = now + 0.06;
				this.track = { plan, graph: createMusic(graph.context, graph.music), start, nextNote: 0 };
				this.nextTrack = start + plan.duration + plan.silence;
			}
			const track = this.track;
			if (!track) return;
			while (track.nextNote < track.plan.notes.length) {
				const note = track.plan.notes[track.nextNote];
				const start = track.start + note.at;
				if (start > now + 0.25) break;
				track.nextNote++;
				if (start >= now - 0.05) track.graph.note(note, Math.max(start, now));
			}
		} catch (error) {
			this.disable(error);
		}
	}

	stats() {
		const state = this.state();
		return { state, counts: { ...this.counts }, bgm: state === "running" && this.track !== null, rain: this.rainLevel,
			packPlayed: this.packPlayed, synthesizedPlayed: this.synthesizedPlayed };
	}

	state(): "running" | "suspended" | "unavailable" {
		if (this.unavailable || this.graph?.context.state === "closed") return "unavailable";
		return this.visible && this.graph?.context.state === "running" ? "running" : "suspended";
	}

	private stopTrack(): void {
		this.track?.graph.stop();
		this.track = null;
	}

	private stopRain(): void {
		const rain = this.rain;
		this.rain = null;
		if (!rain) return;
		try {
			rain.source.stop();
		} finally {
			rain.source.disconnect();
			rain.filter?.disconnect();
			rain.gain.disconnect();
		}
	}

	private disable(reason?: unknown): void {
		if (this.unavailable) return;
		this.unavailable = true;
		if (reason !== undefined) console.warn("audio disabled", reason);
		this.pendingClick = false;
		this.resuming = null;
		const graph = this.graph;
		this.graph = null;
		if (!graph) return;
		try { graph.output.disconnect(); } catch { /* Output is already unavailable. */ }
		try { this.stopTrack(); } catch { /* Closing the context also stops its sources. */ }
		this.track = null;
		try { this.stopRain(); } catch { /* Closing the context also stops the rain source. */ }
		for (const voice of this.voices) {
			try { voice.stop(); } catch { /* Closing the context also stops the voice. */ }
		}
		this.voices.clear();
		this.sampleBuffers = new WeakMap();
		try { void graph.context.close().catch(() => {}); } catch { /* Audio is already disabled. */ }
	}
}
