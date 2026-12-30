import { i18n } from "@/stores/i18n.svelte.js";

export const t = (key: string, params?: Record<string, unknown>) =>
    i18n.t(`settings.torrent_section.${key}`, params as Record<string, string | number>);

export function parseList(raw: string): string[] {
    const seen = new Set<string>();
    for (const part of raw.split(",")) {
        const v = part.trim();
        if (v) seen.add(v);
    }
    return [...seen];
}

export const resolutionOptions = [
    { value: "2160p", label: "2160p (4K)" },
    { value: "1080p", label: "1080p" },
    { value: "720p", label: "720p" },
    { value: "480p", label: "480p" }
];

export const getCodecOptions = () => [
    { value: "any", label: t("codec_any") },
    { value: "x265", label: "HEVC (x265)" },
    { value: "x264", label: "AVC (x264)" },
    { value: "av1", label: "AV1" }
];

export const getBatchOptions = () => [
    { value: "any", label: t("batch_any") },
    { value: "batch", label: t("batch_required") },
    { value: "single", label: t("batch_excluded") }
];
