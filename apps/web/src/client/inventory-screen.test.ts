import test from "node:test";
import assert from "node:assert/strict";
import { CARTOGRAPHY_SCREEN, CONTAINER_KINDS, JOB_SITE_SCREENS, STONECUTTER_SCREEN, TRADING_SCREEN, tradeOfferDisplay, bindInventorySlot, containerScreenVisible, updateClosePending, INVENTORY_ROWS, TABLE_ROWS, FURNACE_ROWS, CHEST_ROWS, inventoryDisplayIndex, inventoryDisplay } from "./inventory-screen.ts";
import { durabilityBar } from "./hotbar.ts";
import { missingTile, textureIconPixels } from "./textures.ts";
import { decodedFixturePack } from "../../test/texture-pack-fixture.mjs";

const fixture = await decodedFixturePack();
const packTile = (name: string): Uint8Array => {
	const tile = fixture.tiles.get(name);
	assert.ok(tile, name);
	return tile;
};

test("inventory display maps all wire slots without mutating server state", () => {
    const slots = Array.from({length:85},(_,item) => ({item:item+1,count:item+1,damage:0}));
    const before = structuredClone(slots);
    const view = inventoryDisplay(slots);
    assert.deepEqual(INVENTORY_ROWS.map(row => row.length),[27,9,4,1,4]);
    assert.deepEqual(view.groups[0].map(s=>s.slot),Array.from({length:27},(_,i)=>i+9));
    assert.deepEqual(view.groups[1].map(s=>s.slot),[0,1,2,3,4,5,6,7,8]);
    assert.deepEqual(view.groups[2].map(s=>s.slot),[36,37,38,39]);
    assert.equal(view.groups[3][0].slot,40);
    assert.deepEqual(view.groups[4].map(s=>s.slot),[81,82,83,84]);
    for (const group of view.groups) for (const {slot,stack} of group) assert.deepEqual(stack,slots[slot]);
    assert.deepEqual(view.cursor,slots[41]);
    assert.deepEqual(slots,before);
    assert.equal(inventoryDisplay([]).cursor,null);
    assert.ok(inventoryDisplay([]).groups.flat().every(s=>s.stack===null));
});

test("pack stick and table pixels are deterministic and distinct", () => {
    const names = ["stick","crafting_table_top","crafting_table_side","crafting_table_bottom"];
    const images = names.map(name=>packTile(name));
    for (let i=0;i<names.length;i++) {
        assert.equal(images[i].length,16*16*4);
        assert.deepEqual(textureIconPixels(names[i], images[i]), new Uint8ClampedArray(images[i]));
        assert.notDeepEqual(images[i],missingTile);
        for (let j=0;j<i;j++) assert.notDeepEqual(images[i],images[j]);
    }
    assert.equal(images[0][3],0);
    assert.equal(images[0][(8*16+7)*4+3],255);
    for (const image of images.slice(1)) assert.ok(image.filter((_,i)=>i%4===3).every(a=>a===255));
});

test("WASM Inventory carries crafting preview and cursor through server-confirmed clicks", async () => {
    const { readFileSync } = await import("node:fs");
    const { ClientCore } = await import("./client-core.ts");
    const { ServerCore, Generator } = await import("../shared/server-core.ts");
    const client = new ClientCore(new WebAssembly.Instance(new WebAssembly.Module(readFileSync(new URL("../wasm/client.wasm",import.meta.url))),{}));
    const server = ServerCore.fromModule(new WebAssembly.Module(readFileSync(new URL("../wasm/server.wasm",import.meta.url))));
    server.start(2026n,Generator.Flat); server.connect(1);
    const send = (packet: Uint8Array) => {
        server.packet(1,packet); server.tick();
        for (const out of server.takeOutbox()) client.packet(out.data);
    };
    send(client.encodeHello(2));
    const log = client.itemRegistry().find(item=>item.name==="oak_log")!.id;
    const planks = client.itemRegistry().find(item=>item.name==="oak_planks")!.id;
    assert.deepEqual(client.inventorySlots[4],{item:log,count:1, damage: 0});
    const packet = client.encodeClickSlot(4,0,false);
    assert.deepEqual(client.inventorySlots[4],{item:log,count:1, damage: 0}); // Encoding does not predict changes.
    send(packet);
    assert.equal(client.inventorySlots[4],null);
    assert.deepEqual(client.inventorySlots[41],{item:log,count:1, damage: 0});
    send(client.encodeClickSlot(36,0,false));
    assert.deepEqual(client.inventorySlots[36],{item:log,count:1, damage: 0});
    assert.deepEqual(client.inventorySlots[40],{item:planks,count:4, damage: 0});
    assert.equal(client.inventorySlots[41],null);
    send(client.encodeClickSlot(40,1,false));
    assert.equal(client.inventorySlots[36],null);
    assert.equal(client.inventorySlots[40],null);
    assert.deepEqual(client.inventorySlots[41],{item:planks,count:4, damage: 0});
    send(client.encodeCloseInventory());
    assert.equal(client.inventorySlots[41],null);
    assert.deepEqual(client.inventorySlots[2],{item:planks,count:5, damage: 0});
    assert.equal(client.inventory.length,36);
});


test("slot activation sends exactly once for pointer and keyboard event sequences", () => {
    for (const { name, events, activation, button, shift, eventButton = 0, expectedShift = shift } of [
        { name: "left mouse", events: ["mousedown", "mouseup", "click"], activation: "click", button: 0, shift: false },
        { name: "shift left mouse", events: ["mousedown", "mouseup", "click"], activation: "click", button: 0, shift: true },
        { name: "Enter", events: ["keydown", "click", "keyup"], activation: "click", button: 0, shift: false },
        { name: "Space", events: ["keydown", "keyup", "click"], activation: "click", button: 0, shift: false },
        { name: "shift Enter", events: ["keydown", "click", "keyup"], activation: "click", button: 0, shift: true },
        { name: "right mouse", events: ["mousedown", "contextmenu", "mouseup"], activation: "contextmenu", button: 1, shift: false, eventButton: 2 },
        { name: "shift right mouse", events: ["mousedown", "contextmenu", "mouseup"], activation: "contextmenu", button: 1, shift: true, eventButton: 2 },
        { name: "menu key (button -1)", events: ["keydown", "contextmenu", "keyup"], activation: "contextmenu", button: 1, shift: false, eventButton: -1 },
        { name: "menu key (button 0)", events: ["keydown", "contextmenu", "keyup"], activation: "contextmenu", button: 1, shift: false, eventButton: 0 },
        { name: "Shift+F10 (button -1)", events: ["keydown", "contextmenu", "keyup"], activation: "contextmenu", button: 1, shift: true, eventButton: -1, expectedShift: false },
        { name: "Shift+F10 (button 0)", events: ["keydown", "contextmenu", "keyup"], activation: "contextmenu", button: 1, shift: true, eventButton: 0, expectedShift: false },
    ]) {
        const target = new EventTarget();
        const sent: Array<{ slot: number; button: number; shift: boolean }> = [];
        bindInventorySlot(target as HTMLButtonElement, 36, (slot, button, shift) => sent.push({slot, button, shift}));
        let activated = false;
        for (const type of events) {
            const event = Object.assign(new Event(type, { cancelable: true }), { shiftKey: shift, button: eventButton });
            target.dispatchEvent(event);
            activated ||= type === activation;
            assert.equal(sent.length, activated ? 1 : 0, `${name}: ${type}`);
            assert.equal(event.defaultPrevented, type === "contextmenu", `${name}: ${type}`);
        }
        assert.deepEqual(sent, [{ slot: 36, button, shift: expectedShift }], name);
    }
});


test("table display maps wire 41–50 without confusing materials, result and cursor", () => {
    const slots = Array.from({ length: 51 }, (_, i) => ({ item: i + 1, count: i + 1, damage: 0 }));
    const before = structuredClone(slots);
    const view = inventoryDisplay(slots, 1);
    assert.deepEqual(TABLE_ROWS.map(row => row.length), [27, 9, 9, 1]);
    assert.deepEqual(view.groups[2].map(s => s.slot), [41,42,43,44,45,46,47,48,49]);
    for (let slot = 41; slot <= 49; slot++) {
        assert.equal(inventoryDisplayIndex(slot, 1), slot + 1);
        assert.deepEqual(view.groups[2][slot - 41].stack, slots[slot + 1]);
    }
    assert.equal(inventoryDisplayIndex(50, 1), 40);
    assert.deepEqual(view.groups[3], [{ slot: 50, stack: slots[40] }]);
    assert.deepEqual(view.cursor, slots[41]);
    for (const { slot, stack } of view.groups.slice(0, 2).flat()) assert.deepEqual(stack, slots[slot]);
    assert.deepEqual(slots, before);
    assert.ok(inventoryDisplay([], 1).groups.flat().every(s => s.stack === null));
});


for (const kind of CONTAINER_KINDS) {
test(`container ${kind} reopens after close and use in one tick`, () => {
    let closePending = updateClosePending(false, { type: "close" });
    assert.equal(containerScreenVisible({ screen: kind, closePending }, kind), false);
    closePending = updateClosePending(closePending, { type: "use" });
    closePending = updateClosePending(closePending, { type: "inventory", screen: kind });
    assert.equal(closePending, false);
    assert.equal(containerScreenVisible({ screen: kind, closePending }, kind), true);
});

test(`container ${kind}: stale open Inventory cannot undo a pending close`, () => {
    let closePending = updateClosePending(false, { type: "close" });
    closePending = updateClosePending(closePending, { type: "inventory", screen: kind });
    assert.equal(closePending, true);
    assert.equal(containerScreenVisible({ screen: kind, closePending }, kind), false);
    closePending = updateClosePending(closePending, { type: "inventory", screen: 0 });
    assert.equal(closePending, false);
    assert.equal(containerScreenVisible({ screen: 0, closePending }, kind), false);
});

test(`container ${kind}: server closure hides an open screen`, () => {
    assert.equal(containerScreenVisible({ screen: kind, closePending: false }, kind), true);
    const closePending = updateClosePending(false, { type: "inventory", screen: 0 });
    assert.equal(containerScreenVisible({ screen: 0, closePending }, kind), false);
});

test(`container ${kind}: a rejected use request leaves the screen closed`, () => {
    let closePending = updateClosePending(true, { type: "use" });
    assert.equal(closePending, false);
    closePending = updateClosePending(closePending, { type: "inventory", screen: 0 });
    assert.equal(containerScreenVisible({ screen: 0, closePending }, kind), false);
});

}

test("furnace display uses wire 51–53 directly and keeps cursor separate", () => {
    const slots = Array.from({ length: 54 }, (_, i) => ({ item: i + 1, count: i + 1, damage: 0 }));
    const before = structuredClone(slots);
    const view = inventoryDisplay(slots, 2);
    assert.deepEqual(FURNACE_ROWS.map(row => row.length), [27, 9, 2, 1]);
    assert.deepEqual(view.groups[2], [51, 52].map(slot => ({ slot, stack: slots[slot] })));
    assert.deepEqual(view.groups[3], [{ slot: 53, stack: slots[53] }]);
    for (const { slot, stack } of view.groups.flat()) {
        assert.equal(inventoryDisplayIndex(slot, 2), slot);
        assert.deepEqual(stack, slots[slot]);
    }
    assert.deepEqual(view.cursor, slots[41]);
    assert.deepEqual(slots, before);
    assert.ok(inventoryDisplay([], 2).groups.flat().every(s => s.stack === null));
    assert.equal(containerScreenVisible({ screen: 1, closePending: false }, 2), false);
    assert.equal(containerScreenVisible({ screen: 2, closePending: false }, 1), false);
});

test("furnace item and block textures are deterministic and distinct", () => {
    const names = ["coal", "copper_ingot", "iron_ingot", "furnace_front", "furnace_side", "furnace_top"];
    const images = names.map(name => packTile(name));
    for (const [i, pixels] of images.entries()) {
        assert.equal(pixels.length, 16 * 16 * 4);
        assert.deepEqual(textureIconPixels(names[i], pixels), new Uint8ClampedArray(pixels));
        assert.notDeepEqual(pixels, missingTile);
        for (let j = 0; j < i; j++) assert.notDeepEqual(pixels, images[j]);
    }
});

test("chest display puts wire 54–80 above inventory and hotbar and keeps cursor separate", () => {
    const slots = Array.from({ length: 81 }, (_, i) => ({ item: i + 1, count: 1, damage: i }));
    const before = structuredClone(slots);
    const view = inventoryDisplay(slots, 3);
    const chestSlots = Array.from({ length: 27 }, (_, i) => i + 54);
    assert.deepEqual(CHEST_ROWS, [chestSlots, INVENTORY_ROWS[0], INVENTORY_ROWS[1]]);
    assert.deepEqual(view.groups.map(group => group.map(({ slot }) => slot)), CHEST_ROWS);
    for (const { slot, stack } of view.groups.flat()) {
        assert.equal(inventoryDisplayIndex(slot, 3), slot);
        assert.deepEqual(stack, slots[slot]);
    }
    assert.deepEqual(view.cursor, slots[41]);
    assert.deepEqual(slots, before);
    assert.ok(inventoryDisplay([], 3).groups.flat().every(s => s.stack === null));
    assert.equal(containerScreenVisible({ screen: 2, closePending: false }, 3), false);
    assert.equal(containerScreenVisible({ screen: 3, closePending: false }, 2), false);
});


test("durability bars hide on new items and use the remaining fraction for width and color", () => {
    assert.equal(durabilityBar(0, 48), null);
    assert.equal(durabilityBar(1, null), null);
    assert.deepEqual(durabilityBar(1, 48), { fraction: 47 / 48, color: "hsl(118, 85%, 55%)" });
    assert.deepEqual(durabilityBar(24, 48), { fraction: 0.5, color: "hsl(60, 85%, 55%)" });
    assert.deepEqual(durabilityBar(47, 48), { fraction: 1 / 48, color: "hsl(3, 85%, 55%)" });
});

test("job-site layouts expose only their input, result and choice slots", async () => {
    const { blockInteraction } = await import("./placement.ts");
    const slots = Array.from({ length: 85 }, (_, i) => ({ item: i + 1, count: 1, damage: 0 }));
    assert.deepEqual(JOB_SITE_SCREENS[CARTOGRAPHY_SCREEN].inputs, ["地図", "白紙の地図"]);
    for (const key of Object.keys(JOB_SITE_SCREENS)) {
        const kind = Number(key) as keyof typeof JOB_SITE_SCREENS;
        const site = JOB_SITE_SCREENS[kind];
        assert.equal(blockInteraction(site.block, false), "open");
        assert.equal(blockInteraction(site.block, true), "place");
        const view = inventoryDisplay(slots, kind);
        assert.deepEqual(view.groups[2], site.inputs.map((_, i) => ({ slot: 41 + i, stack: slots[42 + i] })));
        assert.deepEqual(view.groups[3], [{ slot: 50, stack: slots[40] }]);
        assert.deepEqual(view.groups[4], kind === STONECUTTER_SCREEN
            ? Array.from({ length: 7 }, (_, i) => ({ slot: 43 + i, stack: slots[44 + i] })) : []);
        assert.equal(view.cursor, slots[41]);
    }
});

test("WASM job-site screens carry stonecutter selection, the cartography center and map copies", async () => {
    const { readFileSync } = await import("node:fs");
    const { ClientCore, S2C } = await import("./client-core.ts");
    const { ServerCore, Generator } = await import("../shared/server-core.ts");
    const clientModule = new WebAssembly.Module(readFileSync(new URL("../wasm/client.wasm", import.meta.url)));
    const client = new ClientCore(new WebAssembly.Instance(clientModule, {}));
    const server = ServerCore.fromModule(new WebAssembly.Module(readFileSync(new URL("../wasm/server.wasm", import.meta.url))));
    server.start(2026n, Generator.DebugHills);
    server.connect(1);
    const send = (...packets: Uint8Array[]) => {
        for (const packet of packets) server.packet(1, packet);
        server.tick();
        const outbox = server.takeOutbox().map(out => out.data);
        for (const packet of outbox) assert.notEqual(client.packet(packet), -1);
        return outbox;
    };
    const welcome = send(client.encodeHello(2)).find(packet => packet[0] === S2C.Welcome)!;
    const [x, y, z] = client.spawn.map(Math.floor);
    const tables = new Map(client.blockRegistry().map(block => [block.name, block.first]));
    const item = new Map(client.itemRegistry().map(item => [item.name, item.id]));
    const pos = [x + 1, y + 1, z] as const;
    send(client.encodeSetBlock(...pos, tables.get("stonecutter")!), client.encodeUseBlock(...pos));
    assert.equal(client.screen, STONECUTTER_SCREEN);

    const cut = (slot: number, shift = false) => client.encodeClickSlot(slot, 0, shift);
    send(client.encodeCreativeSetSlot(0, item.get("cobblestone")!, 2), cut(0), cut(41));
    const choices = () => inventoryDisplay(client.inventorySlots, STONECUTTER_SCREEN).groups[4];
    assert.deepEqual(choices().slice(0, 2), [
        { slot: 43, stack: { item: item.get("cobblestone_stairs"), count: 1, damage: 0 } },
        { slot: 44, stack: { item: item.get("cobblestone_slab"), count: 2, damage: 0 } },
    ]);
    assert.equal(client.craftingResult, null);
    send(cut(43));
    assert.deepEqual(client.craftingResult, choices()[0].stack);
    send(cut(50));
    assert.equal(client.table[0]?.count, 1);
    assert.equal(client.inventorySlots[41]?.item, item.get("cobblestone_stairs"));
    send(client.encodeCloseInventory());
    assert.equal(client.screen, 0);
    assert.ok(client.inventory.some(slot => slot?.item === item.get("cobblestone") && slot.count === 1));

    const filledMap = item.get("filled_map")!;
    const blankMap = item.get("empty_map")!;
    send(client.encodeCreativeSetSlot(0, filledMap, 1), client.encodeUseItem(),
        client.encodeCreativeSetSlot(1, blankMap, 1));
    const original = client.inventory[0]!;
    assert.equal(original.item, filledMap);
    assert.ok(original.damage > 0);
    const map = send(client.encodeSetBlock(...pos, 0), client.encodeSetBlock(...pos, tables.get("cartography_table")!),
        client.encodeUseBlock(...pos)).find(packet => packet[0] === S2C.CartographyMap);
    assert.equal(client.screen, CARTOGRAPHY_SCREEN);
    assert.ok(map);
    const center = new DataView(map.buffer, map.byteOffset, map.byteLength);
    assert.deepEqual([center.getUint8(1), center.getInt32(2), center.getInt32(6)], [Generator.DebugHills, pos[0], pos[2]]);
    const unloaded = new ClientCore(new WebAssembly.Instance(clientModule, {}));
    assert.equal(unloaded.packet(welcome), S2C.Welcome);
    assert.equal(unloaded.chunkCount, 0);
    const pixels = unloaded.cartographyMap(map);
    assert.equal(pixels.length, 64 * 64 * 4);
    assert.ok(pixels.every((value, i) => i % 4 !== 3 || value === 255));
    assert.ok(new Set(pixels.filter((_, i) => i % 4 === 1)).size > 1);
    assert.deepEqual(pixels, client.cartographyMap(map));
    assert.equal(unloaded.packet(map.subarray(0, 9)), -1);
    for (const generator of [Generator.Terrain2Villages, Generator.Terrain2VillagesV2]) {
        const villageMap = map.slice();
        villageMap[1] = generator;
        assert.equal(unloaded.packet(villageMap), S2C.CartographyMap);
        assert.equal(unloaded.cartographyMap(villageMap).length, 64 * 64 * 4);
    }

    send(cut(0), cut(41), cut(1), cut(42));
    const copies = { ...original, count: 2 };
    assert.deepEqual(client.craftingResult, copies);
    send(cut(50));
    assert.deepEqual(client.table.slice(0, 2), [null, null]);
    assert.deepEqual(client.inventorySlots[41], copies);
    send(client.encodeCloseInventory());
    assert.equal(client.screen, 0);
});

test("WASM trading screen displays server offers, payment, result and exhausted stock", async () => {
    const { readFileSync } = await import("node:fs");
    const { ClientCore, S2C } = await import("./client-core.ts");
    const { ServerCore, Generator } = await import("../shared/server-core.ts");
    const client = new ClientCore(new WebAssembly.Instance(
        new WebAssembly.Module(readFileSync(new URL("../wasm/client.wasm", import.meta.url))), {}));
    const server = ServerCore.fromModule(
        new WebAssembly.Module(readFileSync(new URL("../wasm/server.wasm", import.meta.url))));
    server.start(2026n, Generator.Flat);
    server.setTime(0n, 6000n);
    server.connect(1);
    const send = (...packets: Uint8Array[]) => {
        for (const packet of packets) server.packet(1, packet);
        server.tick();
        const outbox = server.takeOutbox().map(out => out.data);
        for (const packet of outbox) assert.notEqual(client.packet(packet), -1);
        return outbox;
    };
    send(client.encodeHello(2));
    server.setOperator(1, true);
    send(client.encodeChat("/summon villager"));
    const villager = client.mobs.find(mob => mob.kind === 10)!;
    assert.ok(villager);
    send(client.encodeUseEntity(villager.id));
    assert.equal(client.screen, 0);
    const [x, y, z] = villager.position.map(Math.floor);
    const furnace = client.blockRegistry().find(block => block.name === "blast_furnace")!.first;
    send(client.encodeSetBlock(x + 1, y, z, furnace));
    for (let tick = 0; tick < 110 && client.mobs.find(mob => mob.id === villager.id)?.profession === 0; tick++) send();
    assert.equal(client.mobs.find(mob => mob.id === villager.id)?.profession, 1);

    const update = (packets: Uint8Array[]) => {
        const packet = packets.find(data => data[0] === S2C.TradeOffers);
        assert.ok(packet);
        return client.tradeOffers(packet);
    };
    const opened = update(send(client.encodeUseEntity(villager.id)));
    assert.ok(containerScreenVisible({ screen: client.screen, closePending: false }, TRADING_SCREEN));
    assert.deepEqual(inventoryDisplay(client.inventorySlots, TRADING_SCREEN).groups.slice(2, 4)
        .map(group => group.map(slot => slot.slot)), [[41, 42], [50]]);
    assert.equal(opened.stage, 1);
    assert.deepEqual(tradeOfferDisplay(opened).map(row => [row.slot, row.selected, row.remaining]), [[43, true, 12], [44, false, 8]]);

    const items = client.itemRegistry();
    const emerald = items.find(item => item.name === "emerald")!.id;
    const helmet = items.find(item => item.name === "iron_helmet")!.id;
    const click = (slot: number, shift = false) => client.encodeClickSlot(slot, 0, shift);
    const selected = update(send(click(44), client.encodeCreativeSetSlot(0, emerald, 41), click(0), click(41)));
    assert.deepEqual(selected.offers[1].payment, [{ item: emerald, count: 5, damage: 0 }, null]);
    assert.deepEqual(client.craftingResult, { item: helmet, count: 1, damage: 0 });
    for (let trade = 0; trade < 7; trade++) send(click(50, true));
    const exhausted = tradeOfferDisplay(update(send(click(50, true))))[1];
    assert.equal(exhausted.disabled, true);
    assert.equal(exhausted.status, "×");
    assert.equal(client.inventory.filter(slot => slot?.item === helmet).length, 8);
    assert.equal(client.table[0]?.count, 1);
    assert.equal(client.craftingResult, null);
    send(client.encodeCloseInventory());
    assert.equal(client.screen, 0);
    assert.ok(client.inventory.some(slot => slot?.item === emerald && slot.count === 1));
});
