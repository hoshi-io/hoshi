export type MetadataProvider = 'anilist' | 'mal' | 'kitsu' | 'simkl' | 'shikimori' | 'mangabaka' | 'mangaupdates';

export type TitleLanguage = 'native' | 'romaji' | 'english' | 'chinese';
export type MangaLayout = 'scroll' | 'paged';
export type ReadingDirection = 'ltr' | 'rtl';
export type FitMode = 'width' | 'height' | 'fit';

export type NovelTheme = 'light' | 'dark' | 'sepia' | 'oled' | 'custom';
export type NovelLayout = 'scroll' | 'paged';
export type FontFamily =
    | 'sans' | 'serif' | 'mono'
    | 'literata' | 'merriweather' | 'lora' | 'sourceSerif'
    | 'inter' | 'roboto' | 'nunito' | 'lexend'
    | 'atkinson' | 'openDyslexic' | 'jetbrainsMono';
export type AppFont = 'system' | 'inter' | 'roboto' | 'nunito' | 'outfit' | 'lexend' | 'atkinson' | 'openDyslexic';
export type TextAlign = 'left' | 'justify';

export type MergeStrategy =
    | 'keepHighest'
    | 'keepLocal'
    | 'keepRemote'
    | 'keepLatest'
    | 'anilistFirst'
    | 'malFirst'
    | 'kitsuFirst'
    | 'simklFirst'
    | 'mangabakaFirst'
    | 'shikimoriFirst'
    | 'mangaupdatesFirst';

export type ScoreFormat =
    | 'point10'
    | 'point100'
    | 'point10Decimal'
    | 'point5Stars';

export interface GeneralConfig {
    showAdultContent: boolean;
    blurAdultContent: boolean;
    needSetup: boolean;
    contentTypes: ('anime' | 'manga' | 'novel')[];
}

export interface UiConfig {
    sidebarCollapsed: boolean;
    disableCardTrailers: boolean;
    disableHeroTrailers: boolean;
    titleLanguage: TitleLanguage;
    startPage: 'home' | 'list' | 'schedule' | 'search';
    cardPreviews: boolean;
}

export interface ContentConfig {
    preferredMetadataProvider: MetadataProvider;
    autoUpdateProgress: boolean;
    scoreFormat: ScoreFormat;
}

export interface ExtensionsConfig {
    repoUrls: string[];
}

export interface PlayerConfig {
    autoplayNextEpisode: boolean;
    preferredSubLang: string;
    preferredDubLang: string;
    autoSkipIntro: boolean;
    autoSkipOutro: boolean;
    seekStep: number;
    resumeFromLastPos: boolean;
    hwdec: string,
    scaleAlgorithm: string,
    videoFit: string, // contain | cover | fill
    interpolation: boolean,
    deband: boolean,
    lowPower: boolean,
    anime4kMode: string,
    anime4kTier: string,
    thumbnailsEnabled: boolean;
    thumbnailIntervalSeconds: number;
    thumbnailWidth: number;
    thumbnailQuality: number;
    thumbnailCacheSize: number;
    thumbnailHls: boolean;
    thumbnailTorrent: boolean;
    thumbnailHwdec: boolean;
    thumbnailPreciseSeek: boolean;
}

export interface SubtitleConfig {
    font: string,
    fontSize: number,
    color: string,          // "#RRGGBB" or "#RRGGBBAA"
    borderColor: string,
    borderSize: number,
    backgroundColor: string | null,
    position: number,          // 0-100, sub-pos
    delay: number,
    forceStyle: boolean,      // maps to sub-ass-override no/force
    scale: number;
    shadowColor: string;
    shadowOffset: number;
    justify: "auto" | "left" | "center" | "right";
    sdhFilter: boolean;
    sdhFilterHarder: boolean;
}

export interface MangaConfig {
    layout: MangaLayout;
    direction: ReadingDirection;
    pagesPerView: number;
    fitMode: FitMode;
    gapX: number;
    gapY: number;
    preloadPages: number;
}

export interface NovelConfig {
    theme: NovelTheme;
    fontFamily: FontFamily;
    fontSize: number;
    lineHeight: number;
    maxWidth: number;
    textAlign: TextAlign;
    paragraphSpacing: number;
    layout: NovelLayout;
    pagesPerView: number;
    margin: number;
    letterSpacing: number;
    wordSpacing: number;
    customBg: string;
    customText: string;
}

export interface DiscordConfig {
    enabled: boolean;
    showTitle: boolean;
    hideNsfw: boolean;
    showButtons: boolean;
    showWatching: boolean;
    showReading: boolean;
    showBrowsing: boolean;
    showEpisode: boolean;
    showHoverText: boolean;
    statusDisplay: DiscordStatusDisplay;
}

export type DiscordStatusDisplay = "app" | "title" | "episode";

export interface ListConfig {
    mergeStrategy: MergeStrategy;
    syncOnStartup: boolean;
    syncIntervalSeconds: number;
    privateByDefault: boolean;
}

export interface TorrentConfig {
    autoSelect: boolean;
    preferredGroups: string[];
    preferredResolution: string;
    preferredCodec: string | null;
    preferDualAudio: boolean;
    minSeeders: number;
    excludeKeywords: string[];
    requireBatch: boolean | null;
    fallbackToManual: boolean;
    maxConcurrentTorrents: number;
    downloadRateLimitKbps: number | null;
    uploadRateLimitKbps: number | null;
    stopSeedingOnPlaybackEnd: boolean;
}

export interface StorageConfig {
    maxCacheBytes: number;
    /** 0 = don't keep cached files. */
    cacheTtlSeconds: number;
    minFreeBytes: number;
    /** Android only: downloads wait on mobile data. */
    wifiOnly: boolean;
}

export interface ViewsConfig {
    scheduleView: 'list' | 'calendar';
    scheduleDaysAhead: 3 | 7 | 14;
    timeFormat: '24h' | '12h';
    /** 1 = Monday, 0 = Sunday (Date.getDay numbering). */
    weekStart: 0 | 1;
    listDensity: 'comfortable' | 'compact' | 'rows';
    listBadges: { status: boolean; progress: boolean; score: boolean };
}

export interface AppConfig {
    general: GeneralConfig;
    ui: UiConfig;
    content: ContentConfig;
    extensions: ExtensionsConfig;
    player: PlayerConfig;
    subtitles: SubtitleConfig;
    manga: MangaConfig;
    novel: NovelConfig;
    discord: DiscordConfig;
    list: ListConfig;
    torrent: TorrentConfig;
    storage: StorageConfig;
    views: ViewsConfig;
}