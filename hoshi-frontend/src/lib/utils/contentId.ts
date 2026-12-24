/** Tracker/extension ids as one URL segment: any character in, no "/" out. */
export function encodeContentId(id: string): string {
    const bin = Array.from(new TextEncoder().encode(id), (b) => String.fromCharCode(b)).join("");
    return btoa(bin).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

/** Empty when `value` isn't an encoded id. */
export function decodeContentId(value: string): string {
    try {
        const bin = atob(value.replace(/-/g, "+").replace(/_/g, "/"));
        return new TextDecoder().decode(Uint8Array.from(bin, (c) => c.charCodeAt(0)));
    } catch {
        return "";
    }
}
