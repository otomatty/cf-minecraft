import { mobNames } from "../mobs/catalog.ts";
import { armorMaterials, type Material, type Sound } from "./events.ts";

const blocks: Record<Material, readonly [breakSound: string, place: string | null, dig: string | null, step: string | null]> = {
	stone: ["dig.stone", "place.stone", "hit.stone", "step.stone"],
	wood: ["dig.wood", "place.wood", "hit.wood", "step.wood"],
	earth: ["dig.grass", "place.grass", "hit.grass", "step.grass"],
	sand: ["dig.sand", "place.sand", "hit.sand", "step.sand"],
	gravel: ["dig.gravel", "place.gravel", "hit.gravel", "step.gravel"],
	snow: ["dig.snow", "place.snow", "hit.snow", "step.snow"],
	glass: ["random.glass", null, null, null],
	wool: ["dig.cloth", "place.cloth", "hit.cloth", "step.cloth"],
	plant: ["dig.grass", "place.grass", "hit.grass", "step.grass"],
	water: ["bucket.fill_water", "bucket.empty_water", null, "random.swim"],
	lava: ["bucket.fill_lava", "bucket.empty_lava", null, null],
};
const blockIndex = { break: 0, place: 1, dig: 2, step: 3 } as const;
const movementMaterials = {
	stone: "stone", wood: "wood", earth: "grass", sand: "sand", gravel: "gravel", snow: "snow",
	glass: "stone", wool: "cloth", plant: "grass", water: null, lava: null,
} satisfies Record<Material, string | null>;
const movementKinds = ["jump", "land"] as const;

const mobs: Record<typeof mobNames[number], readonly [ambient: string, hurt: string, death: string]> = {
	cow: ["mob.cow.say", "mob.cow.hurt", "mob.cow.hurt"],
	pig: ["mob.pig.say", "mob.pig.say", "mob.pig.death"],
	chicken: ["mob.chicken.say", "mob.chicken.hurt", "mob.chicken.hurt"],
	sheep: ["mob.sheep.say", "mob.sheep.say", "mob.sheep.say"],
	zombie: ["mob.zombie.say", "mob.zombie.hurt", "mob.zombie.death"],
	skeleton: ["mob.skeleton.say", "mob.skeleton.hurt", "mob.skeleton.death"],
	creeper: ["mob.creeper.say", "mob.creeper.say", "mob.creeper.death"],
	spider: ["mob.spider.say", "mob.spider.say", "mob.spider.death"],
	squid: ["mob.squid.ambient", "mob.squid.hurt", "mob.squid.death"],
	bat: ["mob.bat.idle", "mob.bat.hurt", "mob.bat.death"],
	villager: ["mob.villager.idle", "mob.villager.hit", "mob.villager.death"],
	husk: ["mob.husk.ambient", "mob.husk.hurt", "mob.husk.death"],
	stray: ["mob.stray.ambient", "mob.stray.hurt", "mob.stray.death"],
	drowned: ["mob.drowned.say", "mob.drowned.hurt", "mob.drowned.death"],
	cave_spider: ["mob.spider.say", "mob.spider.say", "mob.spider.death"],
	mooshroom: ["mob.cow.say", "mob.cow.hurt", "mob.cow.hurt"],
	glow_squid: ["mob.glow_squid.ambient", "mob.glow_squid.hurt", "mob.glow_squid.death"],
	zombie_villager: ["mob.zombie_villager.say", "mob.zombie_villager.hurt", "mob.zombie_villager.death"],
	cod: ["mob.fish.flop", "mob.fish.hurt", "mob.fish.hurt"],
	salmon: ["mob.fish.flop", "mob.fish.hurt", "mob.fish.hurt"],
	pufferfish: ["mob.fish.flop", "mob.pufferfish.hurt", "mob.pufferfish.death"],
};
const mobIndex = { mobAmbient: 0, mobHurt: 1, mobDeath: 2 } as const;

const effects = {
	playerHurt: "game.player.hurt",
	swordSwing: "game.player.attack.strong",
	death: "game.player.die",
	eat: "random.eat",
	pickup: "random.pop",
	arrowShoot: "random.bow",
	arrowStick: "random.bowhit",
	arrowHit: "random.bowhit",
	eggThrow: null,
	eggBreak: "block.turtle_egg.break",
	fuse: "random.fuse",
	explosion: "random.explode",
	villagerYes: "mob.villager.yes",
	toolBreak: "random.break",
	shear: "mob.sheep.shear",
	dye: "sign.dye.use",
	click: "random.click",
	fallBig: "damage.fallbig",
	fallSmall: "damage.fallsmall",
	splash: "random.splash",
	lavaPop: "liquid.lavapop",
	lavaAmbient: "liquid.lava",
	waterAmbient: "liquid.water",
	fizz: "random.fizz",
	fire: "fire.fire",
	cave: "ambient.cave",
	chestOpen: "random.chestopen",
	chestClose: "random.chestclosed",
	doorOpen: "open.wooden_door",
	doorClose: "close.wooden_door",
	bubblePop: "hud.bubble.pop",
	screenOpen: "ui.drawer_open",
	screenClose: "ui.drawer_close",
	pageTurn: "item.book.page_turn",
} satisfies Record<Exclude<Sound["kind"], keyof typeof blockIndex | keyof typeof mobIndex | typeof movementKinds[number] | "armorEquip">, string | null>;

export const rainPackEvent = "ambient.weather.rain";
const cherryDoor = { doorOpen: "open.cherry_wood_door", doorClose: "close.cherry_wood_door" };
export const packSoundAliases: Readonly<Record<string, string>> = {
	"mob.pufferfish.hurt": "mob.puffer_fish.hurt",
	"mob.pufferfish.death": "mob.puffer_fish.death",
};

export const packSoundEvents: readonly string[] = [...new Set([
	...Object.values(blocks).flat(),
	...Object.values(mobs).flat(),
	...Object.values(effects),
	...Object.values(cherryDoor),
	...[...Object.values(armorMaterials), "generic"].map(material => `armor.equip_${material}`),
	rainPackEvent,
	...Object.values(movementMaterials).flatMap(material => material === null ? [] : movementKinds.map(kind => `${kind}.${material}`)),
].filter(event => event !== null))];

export function packSoundEvent(sound: Sound): string | null {
	if ((sound.kind === "doorOpen" || sound.kind === "doorClose") && sound.cherry) return cherryDoor[sound.kind];
	if (sound.kind === "armorEquip") return `armor.equip_${sound.material}`;
	if ("material" in sound) {
		if (sound.kind === "jump" || sound.kind === "land") {
			const material = movementMaterials[sound.material];
			return material === null ? null : `${sound.kind}.${material}`;
		}
		return blocks[sound.material][blockIndex[sound.kind]];
	}
	if ("mob" in sound) {
		const name = mobNames.at(sound.mob);
		return name === undefined ? null : mobs[name][mobIndex[sound.kind]];
	}
	return effects[sound.kind];
}
