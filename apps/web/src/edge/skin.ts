// PNG checks that do not decode the image. The Worker only reads the signature and IHDR.

export const MAX_SKIN_PNG_BYTES = 16 * 1024;

const PNG_SIGNATURE = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];

export function skinObjectKey(hash: string): string {
	return `skins/${hash}.png`;
}

/** Returns a Japanese error, or null when the bytes may be stored. */
export function validateSkinPng(bytes: Uint8Array): string | null {
	if (bytes.length > MAX_SKIN_PNG_BYTES) return "画像は 16 KiB 以下である必要があります";
	if (bytes.length < PNG_SIGNATURE.length || PNG_SIGNATURE.some((byte, index) => bytes[index] !== byte)) {
		return "PNG の署名が不正です";
	}
	// signature + length + type + 13-byte IHDR + CRC
	if (bytes.length < 8 + 4 + 4 + 13 + 4) return "最初のチャンクが IHDR ではありません";
	const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
	const length = view.getUint32(8);
	const type = String.fromCharCode(bytes[12], bytes[13], bytes[14], bytes[15]);
	if (type !== "IHDR" || length !== 13) return "最初のチャンクが IHDR ではありません";
	const width = view.getUint32(16);
	const height = view.getUint32(20);
	if (width !== 64 || (height !== 64 && height !== 32)) {
		return "幅は 64、高さは 64 または 32 である必要があります";
	}
	if (bytes[24] !== 8) return "ビット深度は 8 である必要があります";
	const color = bytes[25];
	if (color !== 6 && color !== 2 && color !== 3) {
		return "色の種類は RGBA、RGB、パレットのいずれかである必要があります";
	}
	return null;
}

export async function sha256Hex(bytes: Uint8Array): Promise<string> {
	const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
	return [...digest].map(byte => byte.toString(16).padStart(2, "0")).join("");
}
