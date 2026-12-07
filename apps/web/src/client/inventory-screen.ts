import type { InventorySlot, TradeOffers } from "./client-core.ts";
export const INVENTORY_ROWS = [
    Array.from({ length: 27 }, (_, i) => i + 9),
    Array.from({ length: 9 }, (_, i) => i),
    [36, 37, 38, 39],
    [40],
    [81, 82, 83, 84],
];
export const TABLE_ROWS = [INVENTORY_ROWS[0], INVENTORY_ROWS[1],
    Array.from({ length: 9 }, (_, i) => i + 41), [50]];

export const FURNACE_ROWS = [INVENTORY_ROWS[0], INVENTORY_ROWS[1], [51, 52], [53]];
export const CHEST_ROWS = [Array.from({ length: 27 }, (_, i) => i + 54), INVENTORY_ROWS[0], INVENTORY_ROWS[1]];
export const BLAST_FURNACE_SCREEN = 4;
export const SMOKER_SCREEN = 5;
export const BARREL_SCREEN = 6;
export const STONECUTTER_SCREEN = 9;
export const CARTOGRAPHY_SCREEN = 13;
export const TRADING_SCREEN = 15;
const TRADE_CHOICE_START = 43;
export const MAX_TRADE_OFFERS = 5;
export const JOB_SITE_SCREENS = {
    7: { block: "grindstone", title: "砥石", inputs: ["道具", "同じ種類の道具"] },
    8: { block: "smithing_table", title: "鍛冶台", inputs: ["道具", "修理素材"] },
    9: { block: "stonecutter", title: "石切台", inputs: ["石材"] },
    10: { block: "loom", title: "機織り機", inputs: ["白い羊毛", "染料"] },
    11: { block: "fletching_table", title: "矢細工台", inputs: ["棒", "羽根"] },
    12: { block: "brewing_stand", title: "醸造台", inputs: ["果物", "小麦"] },
    13: { block: "cartography_table", title: "製図台", inputs: ["地図", "白紙の地図"] },
    14: { block: "lectern", title: "書見台", inputs: ["道具"] },
} as const;
type JobSiteKind = keyof typeof JOB_SITE_SCREENS;
const jobSiteKinds = Object.keys(JOB_SITE_SCREENS).map(Number) as JobSiteKind[];
export const CONTAINER_KINDS = [1, 2, 3, ...jobSiteKinds, TRADING_SCREEN] as const;
export type InventoryScreenKind = 0 | typeof CONTAINER_KINDS[number];
export const JOB_SITE_BLOCKS: ReadonlySet<string> = new Set(Object.values(JOB_SITE_SCREENS).map(site => site.block));

const forJobSite = (inputs: number[], choices: number[] = []) =>
    [INVENTORY_ROWS[0], INVENTORY_ROWS[1], inputs, [50], choices];
export const STONECUTTER_CHOICES = Array.from({ length: 7 }, (_, i) => i + 43);
const TWO_INPUTS = forJobSite([41, 42]);
export const SCREEN_ROWS = {
    0: INVENTORY_ROWS, 1: TABLE_ROWS, 2: FURNACE_ROWS, 3: CHEST_ROWS,
    7: TWO_INPUTS, 8: TWO_INPUTS, 9: forJobSite([41], STONECUTTER_CHOICES),
    10: TWO_INPUTS, 11: TWO_INPUTS, 12: TWO_INPUTS, 13: TWO_INPUTS, 14: forJobSite([41]), 15: TWO_INPUTS,
} as const;

/** Table and job-site slots skip cursor 41, and share the result display index. */
export function inventoryDisplayIndex(slot: number, kind: InventoryScreenKind = 0): number {
    if (kind === 1 || kind >= 7) {
        if (slot >= 41 && slot <= 49) return slot + 1;
        if (slot === 50) return 40;
    }
    return slot;
}
export function inventoryDisplay(slots: readonly (InventorySlot | null)[], kind: InventoryScreenKind = 0) {
    return {
        groups: SCREEN_ROWS[kind].map(row => row.map(slot => ({ slot, stack: slots[inventoryDisplayIndex(slot, kind)] ?? null }))),
        cursor: slots[41] ?? null,
    };
}

/** Native button activation covers both pointer and keyboard input. */
export function bindInventorySlot(
    button: Pick<HTMLButtonElement, "addEventListener">,
    slot: number,
    send: (slot: number, button: 0 | 1, shift: boolean) => void,
): void {
    button.addEventListener("click", event => send(slot, 0, event.shiftKey));
    button.addEventListener("contextmenu", event => {
        event.preventDefault();
        send(slot, 1, event.button === 2 && event.shiftKey);
    });
}

/** Local close intent survives stale Inventory packets until confirmed or superseded. */
export function updateClosePending(
    closePending: boolean,
    event: { type: "close" } | { type: "use" } | { type: "inventory"; screen: number },
): boolean {
    if (event.type === "close") return true;
    if (event.type === "use") return false;
    return event.screen === 0 ? false : closePending;
}

export function containerScreenVisible({ screen, closePending }: { screen: number; closePending: boolean }, kind: Exclude<InventoryScreenKind, 0>): boolean {
    const layout = screen === BARREL_SCREEN ? 3 : screen === BLAST_FURNACE_SCREEN || screen === SMOKER_SCREEN ? 2 : screen;
    return layout === kind && !closePending;
}

export function tradeOfferDisplay(trades: TradeOffers) {
    return trades.offers.map((offer, index) => ({
        ...offer,
        slot: TRADE_CHOICE_START + index,
        selected: index === trades.selected,
        disabled: offer.remaining === 0,
        status: offer.remaining === 0 ? "×" : `残り ${offer.remaining}`,
    }));
}
