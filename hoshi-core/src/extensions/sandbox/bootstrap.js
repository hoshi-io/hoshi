"use strict";

globalThis.console = {
    _fmt: (args) => args.map(a =>
        (a !== null && typeof a === "object") ? JSON.stringify(a) : String(a)
    ).join(" "),
    log:   function(...args) { __native_log("[LOG] "   + console._fmt(args)); },
    info:  function(...args) { __native_log("[INFO] "  + console._fmt(args)); },
    warn:  function(...args) { __native_log("[WARN] "  + console._fmt(args)); },
    error: function(...args) { __native_log("[ERROR] " + console._fmt(args)); },
    debug: function(...args) { __native_log("[DEBUG] " + console._fmt(args)); },
};

globalThis.crypto = {
    md5:    (data) => __native_crypto_hash("md5",    data),
    sha1:   (data) => __native_crypto_hash("sha1",   data),
    sha256: (data) => __native_crypto_hash("sha256", data),
    sha512: (data) => __native_crypto_hash("sha512", data),

    hmac: {
        sha1:   (keyHex, data) => {
            const r = __native_crypto_hmac("sha1",   keyHex, data);
            if (r && typeof r === "object" && r.error) throw new Error(r.error);
            return r;
        },
        sha256: (keyHex, data) => {
            const r = __native_crypto_hmac("sha256", keyHex, data);
            if (r && typeof r === "object" && r.error) throw new Error(r.error);
            return r;
        },
        sha512: (keyHex, data) => {
            const r = __native_crypto_hmac("sha512", keyHex, data);
            if (r && typeof r === "object" && r.error) throw new Error(r.error);
            return r;
        },
    },

    aes: {
        encrypt: (keyHex, dataHex, opts = {}) => {
            const r = __native_crypto_aes(
                "encrypt", keyHex, dataHex,
                opts.iv ?? null, opts.mode ?? "cbc"
            );
            if (r && typeof r === "object" && r.error) throw new Error(r.error);
            return r;
        },
        decrypt: (keyHex, dataHex, opts = {}) => {
            const r = __native_crypto_aes(
                "decrypt", keyHex, dataHex,
                opts.iv ?? null, opts.mode ?? "cbc"
            );
            if (r && typeof r === "object" && r.error) throw new Error(r.error);
            return r;
        },

        gcm: {
            encrypt: (keyHex, dataHex, opts = {}) => {
                const r = __native_crypto_aes("encrypt", keyHex, dataHex, opts.iv ?? null, "gcm");
                if (r && typeof r === "object" && r.error) throw new Error(r.error);
                return r;
            },
            decrypt: (keyHex, dataHex, opts = {}) => {
                const r = __native_crypto_aes("decrypt", keyHex, dataHex, opts.iv ?? null, "gcm");
                if (r && typeof r === "object" && r.error) throw new Error(r.error);
                return r;
            },
        },
    },

    hex: {
        fromString: (str) => Array.from(str).map(c =>
            c.charCodeAt(0).toString(16).padStart(2, "0")).join(""),
        toString:   (hex) => hex.match(/.{2}/g)
            .map(b => String.fromCharCode(parseInt(b, 16))).join(""),
        fromBase64: (b64) => crypto.hex.fromString(atob(b64)),
        toBase64:   (hex) => btoa(crypto.hex.toString(hex)),
    },
};
globalThis.fetch = async function(url, options) {
    if (typeof url !== "string" || url.length === 0) {
        throw new TypeError("fetch: url must be a non-empty string");
    }

    options = options || {};

    const method      = (options.method || "GET").toUpperCase();
    let body = "";
    let headersObj = options.headers || {};

    if (options.body instanceof FormData) {
        body = options.body.__serialize();
        headersObj["Content-Type"] = "application/x-www-form-urlencoded";
    } else if (options.body !== undefined && options.body !== null) {
        body = String(options.body);
    }

    const headersJson = JSON.stringify(headersObj);

    const rawJson = __native_fetch(url, method, headersJson, body);
    const raw     = JSON.parse(rawJson);

    if (raw.error) {
        throw new TypeError("fetch failed: " + raw.error);
    }
    
    const responseBody = raw.body;
    return {
        ok:     raw.ok,
        status: raw.status,
        url:    raw.url || url,
        cookies: raw.cookies,
        headers: __makeHeaders(raw.headers),
        text: async function() { return responseBody; },
        json: async function() {
            try {
                return JSON.parse(responseBody);
            } catch (e) {
                throw new SyntaxError("fetch response is not valid JSON: " + e.message);
            }
        },
        arrayBuffer: async function() {
            const arr = new Uint8Array(responseBody.length);
            for (let i = 0; i < responseBody.length; i++) {
                arr[i] = responseBody.charCodeAt(i) & 0xFF;
            }
            return arr.buffer;
        },
    };
};

globalThis.fetchSync = function(url, options) {
    options = options || {};
    const method = (options.method || "GET").toUpperCase();
    let body = "";
    let headersObj = options.headers || {};

    if (options.body instanceof FormData) {
        body = options.body.__serialize();
        headersObj["Content-Type"] = "application/x-www-form-urlencoded";
    } else if (options.body !== undefined && options.body !== null) {
        body = String(options.body);
    }

    const headersJson = JSON.stringify(headersObj);
    const rawJson = __native_fetch(url, method, headersJson, body);
    const raw = JSON.parse(rawJson);

    if (raw.error) throw new TypeError("fetchSync failed: " + raw.error);

    return {
        text: raw.body,
        status: raw.status,
        ok: raw.ok,
        url: raw.url || url,
        cookies: raw.cookies ?? {},
        headers: __makeHeaders(raw.headers),
    };
};

// Header names arrive lowercased; repeated headers are joined with ", ".
function __makeHeaders(map) {
    const h = map || {};
    return {
        get:     (name) => h[String(name).toLowerCase()] ?? null,
        has:     (name) => String(name).toLowerCase() in h,
        keys:    () => Object.keys(h)[Symbol.iterator](),
        entries: () => Object.entries(h)[Symbol.iterator](),
        forEach: (fn) => Object.entries(h).forEach(([k, v]) => fn(v, k)),
        [Symbol.iterator]() { return Object.entries(h)[Symbol.iterator](); },
    };
}

globalThis.URL = class URL {
    constructor(input, base) {
        let full = input;
        if (base) {
            if (/^https?:\/\//i.test(input)) {
                full = input;
            } else {
                const b = String(base).replace(/\/$/, "");
                full = input.startsWith("/")
                    ? b.replace(/(https?:\/\/[^/]+).*/, "$1") + input
                    : b + "/" + input.replace(/^\.\//, "");
            }
        }

        const m = String(full).match(
            /^(https?):\/\/([^/?#]+)([^?#]*)(\?[^#]*)?(#.*)?$/i
        );
        if (!m) throw new TypeError("Invalid URL: " + full);

        this.protocol = m[1].toLowerCase() + ":";
        this.host     = m[2];
        this.hostname = m[2].split(":")[0];
        this.port     = m[2].includes(":") ? m[2].split(":")[1] : "";
        this.pathname = m[3] || "/";
        this.search   = m[4] || "";
        this.hash     = m[5] || "";
        this.origin   = this.protocol + "//" + this.host;
        this.href     = full;
    }

    toString()     { return this.href; }
    toJSON()       { return this.href; }

    get searchParams() {
        return new URLSearchParams(this.search);
    }
};

// parseHTML(html) parses once (natively); `$(selector)` returns a Selection, an Array of
// HtmlNode handles. Reads and edits go to the native tree on demand.
class HtmlNode {
    constructor(doc, h) { this._d = doc; this._h = h; }

    get tag()   { return __dom_get(this._d, this._h, "tag"); }
    get name()  { return this.tag; }
    get type()  { return __dom_get(this._d, this._h, "type"); }
    get data()  { return this.type === "text" || this.type === "comment" ? this.text() : undefined; }
    get attribs() { return this.attrs(); }

    text()     { return __dom_get(this._d, this._h, "text") ?? ""; }
    ownText()  { return __dom_get(this._d, this._h, "own_text") ?? ""; }
    html()     { return __dom_get(this._d, this._h, "html"); }
    outer()    { return __dom_get(this._d, this._h, "outer"); }
    attrs()    { return JSON.parse(__dom_get(this._d, this._h, "attrs") || "{}"); }
    attr(name, value) {
        if (value === undefined) return __dom_attr(this._d, this._h, String(name));
        if (value === null) return this.removeAttr(name);
        __dom_edit(this._d, this._h, "set_attr", String(name), String(value));
        return this;
    }
    removeAttr(name) { __dom_edit(this._d, this._h, "remove_attr", String(name), ""); return this; }
    is(sel)    { return __dom_is(this._d, this._h, String(sel)); }

    find(sel)        { return Selection._of(this._d, __dom_select(this._d, this._h, String(sel))); }
    closest(sel)     { const h = __dom_closest(this._d, this._h, String(sel)); return Selection._of(this._d, h == null ? [] : [h]); }
    parent(sel)      { return this._nav("parent", sel); }
    children(sel)    { return this._nav("children", sel); }
    contents()       { return this._nav("contents"); }
    next(sel)        { return this._nav("next", sel); }
    nextNode()       { return this._nav("next_node")[0] ?? null; } // text nodes included
    prev(sel)        { return this._nav("prev", sel); }
    nextAll(sel)     { return this._nav("next_all", sel); }
    prevAll(sel)     { return this._nav("prev_all", sel); }
    siblings(sel)    { return this._nav("siblings", sel); }
    parents(sel) {
        const out = [];
        for (let p = this.parent()[0]; p; p = p.parent()[0]) if (!sel || p.is(sel)) out.push(p._h);
        return Selection._of(this._d, out);
    }
    _nav(dir, sel) {
        const s = Selection._of(this._d, __dom_nav(this._d, this._h, dir));
        return sel ? s.filter(String(sel)) : s;
    }

    remove()   { __dom_edit(this._d, this._h, "remove", "", ""); return this; }
    unwrap()   { __dom_edit(this._d, this._h, "unwrap", "", ""); return this; }
    empty()    { __dom_edit(this._d, this._h, "empty", "", ""); return this; }
    setText(s) { __dom_edit(this._d, this._h, "set_text", String(s ?? ""), ""); return this; }

    // s is an HTML string, an HtmlNode, or an array / Selection of those. A node from the
    // same document is moved (like jQuery), a node from another document is copied.
    setHtml(s) { return __insert(this, "set_html", s); }
    before(s)  { return __insert(this, "before", s); }
    after(s)   { return __insert(this, "after", s); }
    prepend(s) { return __insert(this, "prepend", s); }
    append(s)  { return __insert(this, "append", s); }
    replaceWith(s) { return __insert(this, "replace", s); }

    // old snapshot shape, kept for extensions that read it
    get _raw() {
        const n = this;
        return {
            get text() { return n.text(); }, get html() { return n.html(); }, get outer() { return n.outer(); },
            get attrs() { return n.attrs(); }, get tag() { return n.tag; }, get own_text() { return n.ownText(); },
        };
    }
}

// Flattens an insert argument into the native item list: a string is HTML to parse, a number
// is the handle of a node to move.
function __insertItems(target, s) {
    const items = [];
    (function walk(x) {
        if (x instanceof HtmlNode) items.push(x._d === target._d ? x._h : (x.outer() ?? ""));
        else if (Array.isArray(x)) x.forEach(walk);
        else items.push(String(x ?? ""));
    })(s);
    return items;
}

function __insert(target, op, s) {
    __dom_insert(target._d, target._h, op, JSON.stringify(__insertItems(target, s)));
    return target;
}

// Replaces nodes in an insert argument by their HTML, so inserting it leaves the originals alone.
function __copyOf(s) {
    if (s instanceof HtmlNode) return s.outer() ?? "";
    if (Array.isArray(s)) return s.map(__copyOf);
    return s;
}

class Selection extends Array {
    static get [Symbol.species]() { return Array; }

    static _of(doc, handles) {
        const s = new this();
        for (const h of handles) s.push(new HtmlNode(doc, h));
        return s;
    }
    _make(nodes) {
        const seen = new Set();
        const handles = [];
        let doc;
        for (const n of nodes) {
            if (!(n instanceof HtmlNode) || seen.has(`${n._d}:${n._h}`)) continue;
            seen.add(`${n._d}:${n._h}`);
            doc ??= n._d;
            handles.push(n._h);
        }
        const C = this.constructor;
        if (doc === undefined) return new C();
        return C._of(doc, handles.length > 1 ? __dom_sort(doc, handles) : handles);
    }
    _flat(fn) { return this._make(Array.prototype.flatMap.call(this, (n) => Array.from(fn(n)))); }

    text()      { return Array.prototype.map.call(this, (n) => n.text()).join(""); }
    // Inserting nodes into several targets copies them into all but the last, which gets the
    // originals, as jQuery does.
    _insertEach(method, s) {
        const last = this.length - 1;
        this.forEach((n, i) => n[method](i < last ? __copyOf(s) : s));
        return this;
    }
    html(s)     { if (s !== undefined) return this._insertEach("setHtml", s); return this.length ? this[0].html() : null; }
    outer()     { return this.length ? this[0].outer() : null; }
    attr(name, value) {
        if (value === undefined) return this.length ? this[0].attr(name) : null;
        this.forEach((n) => n.attr(name, value));
        return this;
    }
    removeAttr(name) { this.forEach((n) => n.removeAttr(name)); return this; }
    is(sel)     { return Array.prototype.some.call(this, (n) => n.is(sel)); }

    // Array's find/filter still work when given a function
    find(sel)   { return typeof sel === "function" ? super.find(sel) : this._flat((n) => n.find(sel)); }
    filter(sel) {
        if (typeof sel === "function") return super.filter(sel);
        return this._make(Array.prototype.filter.call(this, (n) => n.is(sel)));
    }
    not(sel)    { return this._make(Array.prototype.filter.call(this, (n) => !n.is(sel))); }
    eq(i)       { const n = this.at(i); return this._make(n ? [n] : []); }
    first()     { return this.eq(0); }
    last()      { return this.eq(-1); }

    parent(sel)   { return this._flat((n) => n.parent(sel)); }
    parents(sel)  { return this._flat((n) => n.parents(sel)).reverse(); } // innermost first, like jQuery
    closest(sel)  { return this._flat((n) => n.closest(sel)); }
    children(sel) { return this._flat((n) => n.children(sel)); }
    contents()    { return this._flat((n) => n.contents()); }
    next(sel)     { return this._flat((n) => n.next(sel)); }
    prev(sel)     { return this._flat((n) => n.prev(sel)); }
    nextAll(sel)  { return this._flat((n) => n.nextAll(sel)); }
    prevAll(sel)  { return this._flat((n) => n.prevAll(sel)); }
    siblings(sel) { return this._flat((n) => n.siblings(sel)); }

    remove()        { this.forEach((n) => n.remove()); return this; }
    unwrap()        { this.forEach((n) => n.unwrap()); return this; }
    empty()         { this.forEach((n) => n.empty()); return this; }
    before(s)       { return this._insertEach("before", s); }
    after(s)        { return this._insertEach("after", s); }
    prepend(s)      { return this._insertEach("prepend", s); }
    append(s)       { return this._insertEach("append", s); }
    replaceWith(s)  { return this._insertEach("replaceWith", s); }
}

globalThis.HtmlNode = HtmlNode;
globalThis.Selection = Selection;

globalThis.parseHTML = function(html) {
    const doc = __dom_parse(String(html ?? ""));
    const root = new HtmlNode(doc, 0);
    function $(selector) {
        if (selector instanceof Selection) return selector;
        if (selector instanceof HtmlNode) return Selection._of(selector._d, [selector._h]);
        if (Array.isArray(selector)) return new Selection()._make(selector);
        return root.find(selector);
    }
    $.root = () => Selection._of(doc, [0]);
    $.html = () => root.html();
    $.text = () => root.text();
    return $;
};

globalThis.URLSearchParams = class URLSearchParams {
    constructor(init) {
        this._map = new Map();
        if (typeof init === "string") {
            init.replace(/^\?/, "").split("&").forEach(pair => {
                if (!pair) return;
                const idx = pair.indexOf("=");
                const k   = decodeURIComponent(idx < 0 ? pair : pair.slice(0, idx));
                const v   = decodeURIComponent(idx < 0 ? ""   : pair.slice(idx + 1));
                this._map.set(k, v);
            });
        } else if (init && typeof init === "object") {
            Object.entries(init).forEach(([k, v]) => this._map.set(k, String(v)));
        }
    }

    get(k)      { return this._map.has(k) ? this._map.get(k) : null; }
    getAll(k)   { return this._map.has(k) ? [this._map.get(k)] : []; }
    has(k)      { return this._map.has(k); }
    set(k, v)   { this._map.set(k, String(v)); }
    append(k,v) { this._map.set(k, String(v)); }
    delete(k)   { this._map.delete(k); }
    keys()      { return this._map.keys(); }
    values()    { return this._map.values(); }
    entries()   { return this._map.entries(); }

    toString() {
        const parts = [];
        this._map.forEach((v, k) =>
            parts.push(encodeURIComponent(k) + "=" + encodeURIComponent(v))
        );
        return parts.join("&");
    }
};

(function() {
    const CHARS = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    globalThis.btoa = function(str) {
        let out = "", i = 0, bits = 0, acc = 0;
        str = String(str);
        for (; i < str.length; i++) {
            acc  = (acc << 8) | (str.charCodeAt(i) & 0xFF);
            bits += 8;
            while (bits >= 6) {
                bits -= 6;
                out += CHARS[(acc >> bits) & 0x3F];
            }
        }
        if (bits > 0) out += CHARS[(acc << (6 - bits)) & 0x3F];
        while (out.length % 4) out += "=";
        return out;
    };

    globalThis.atob = function(b64) {
        b64 = String(b64).replace(/[^A-Za-z0-9+/]/g, "");
        let out = "", bits = 0, acc = 0;
        for (let i = 0; i < b64.length; i++) {
            const idx = CHARS.indexOf(b64[i]);
            if (idx < 0) continue;
            acc  = (acc << 6) | idx;
            bits += 6;
            if (bits >= 8) {
                bits -= 8;
                out += String.fromCharCode((acc >> bits) & 0xFF);
            }
        }
        return out;
    };
})();

if (typeof globalThis.File === "undefined") {
    globalThis.File = class File {
        constructor(bits, name, opts) {
            this.name = name;
            this.size = 0;
            this.type = (opts && opts.type) || "";
        }
    };
}

if (typeof globalThis.FormData === "undefined") {
    globalThis.FormData = class FormData {
        constructor() { this._entries = []; }
        append(k, v) { this._entries.push([k, v]); }
        get(k)       { const e = this._entries.find(([key]) => key === k); return e ? e[1] : null; }
        has(k)       { return this._entries.some(([key]) => key === k); }
        __serialize() {
            return this._entries
                .map(([k, v]) => encodeURIComponent(k) + "=" + encodeURIComponent(v))
                .join("&");
        }
    };
}

if (typeof setTimeout === "undefined") {
    let __timer_id = 1;
    const __timers = new Map();
    globalThis.setTimeout = (fn, ms, ...args) => {
        const id = __timer_id++;
        __timers.set(id, true);
        __native_sleep(Number(ms) || 0);
        if (__timers.has(id)) {
            try {
                fn(...args);
            } finally {
                __timers.delete(id);
            }
        }
        return id;
    };
    globalThis.clearTimeout = (id) => {
        __timers.delete(id);
    };
    globalThis.setInterval = (fn, ms, ...args) => {
        throw new Error(
            "setInterval is not supported in this sandbox. " +
            "Use waitUntil(conditionFn, { interval, timeout }) for polling."
        );
    };

    globalThis.waitUntil = async function(conditionFn, opts = {}) {
        const interval = opts.interval ?? 500;
        const timeout  = opts.timeout  ?? 10_000;
        const deadline = Date.now() + timeout;

        while (Date.now() < deadline) {
            const result = await conditionFn();
            if (result !== undefined && result !== null && result !== false)
                return result;
            await new Promise(r => setTimeout(r, interval));
        }

        throw new Error(`waitUntil: timed out after ${timeout}ms`);
    };

    globalThis.clearInterval = (id) => {
        __timers.delete(id);
    };
}
globalThis.headless = {
    get available() { return !!__headless_available; },

    fetch: async function(url, options = {}) {
        if (!__headless_available) {
            throw new Error("headless.fetch: not available on this platform");
        }

        const opts = {
            wait_for:   _normalizeWaitFor(options.waitFor ?? options.wait_for),
            javascript: options.javascript ?? null,
            block:      _normalizeBlock(options.block  || []),
            capture:    options.capture    || [],
            timeout_ms: options.timeoutMs  ?? options.timeout_ms ?? 15000,
        };

        const rawJson = __native_headless_sync(url, JSON.stringify(opts));
        const raw = JSON.parse(rawJson);

        if (raw.error) {
            throw new Error("headless.fetch failed: " + raw.error);
        }

        return raw;
    },
};

function _normalizeWaitFor(value) {
    if (!value || value === "dom_ready" || value === "domready")  return "dom_ready";
    if (value === "network_idle" || value === "networkidle")       return "network_idle";
    if (typeof value === "object" && value.selector)               return { selector: value.selector };
    if (typeof value === "string")                                 return { selector: value };
    return "dom_ready";
}

function _normalizeBlock(arr) {
    return arr.map(item => {
        if (item === "images")     return "images";
        if (item === "fonts")      return "fonts";
        if (item === "media")      return "media";
        if (item === "stylesheet") return "stylesheet";
        return { pattern: item };
    });
}

globalThis.state = {
    get(key, defaultValue = undefined) {
        const raw = __native_state_get(String(key));
        const val = JSON.parse(raw);
        return (val === null && defaultValue !== undefined) ? defaultValue : val;
    },

    set(key, value) {
        __native_state_set(String(key), JSON.stringify(value ?? null));
    },

    delete(key) {
        __native_state_delete(String(key));
    },

    has(key) {
        return __native_state_has(String(key));
    },

    keys() {
        return JSON.parse(__native_state_keys());
    },

    update(key, fn, defaultValue = {}) {
        const current = this.get(key, defaultValue);
        const next    = fn(current);
        this.set(key, next);
        return next;
    },
};