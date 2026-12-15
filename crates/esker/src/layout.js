// Layout probe for `esker layout`. Evaluated in the page as a function expression and called
// with {minArea, w, h}; returns a JSON string, {findings, covered}, both arrays of
//   { kind, selectors: [..], rects: [{x,y,w,h}, ..], overlap_area }
// A finding between two elements where the text is fully hidden behind an opaque element goes
// in `covered` instead of `findings`: every point of a 3x3 grid over each of its text rects has an
// opaque, non-media element painted above it (root.elementsFromPoint, so pointer-events: none
// elements are never covers).
// Text and shapes in the same svg are compared only when the shape is painted after the text
// (later in tree order), paints a visible fill or stroke, and is above the text at a sampled point.
// A `stroke-text` finding is an outline (an svg stroke, or the border of an HTML element with no
// background) that runs through a text box; only the stroke is measured, so the outline around a
// label is clean. An `overflowing-text` finding is text that leaves its visual box.
// A `low-contrast` finding is text under the WCAG contrast ratio against a background that
// resolves to one opaque colour.
// A `clipped-shape` finding is an svg shape (stroke included) cut by the svg that holds it.
// A text box is one line fragment, as wide as the line and as tall as the glyph ink of its
// string, not the taller font box, so normally spaced lines do not overlap.
// Only DOM and canvas text metrics are used. Elements in the page and in open shadow roots are visited; an
// element with a `data-overlap-ok` attribute, and everything inside it, is never reported.
(({ minArea, w, h }) => {
	const r1 = (n) => Math.round(n * 10) / 10;
	const box = (r) => ({ x: r1(r.left), y: r1(r.top), w: r1(r.width), h: r1(r.height) });
	const area = (r) => Math.max(0, r.right - r.left) * Math.max(0, r.bottom - r.top);
	const inter = (a, b) =>
		area({
			left: Math.max(a.left, b.left),
			top: Math.max(a.top, b.top),
			right: Math.min(a.right, b.right),
			bottom: Math.min(a.bottom, b.bottom),
		});
	// Zero area is never a finding, even with --min-area 0.
	const tiny = (a) => !(a > 0) || a < minArea;
	const canvas = { left: 0, top: 0, right: w, bottom: h };

	const SKIP = new Set([
		"script", "style", "link", "meta", "template", "noscript", "title", "head",
		"defs", "clippath", "mask", "pattern", "symbol", "marker", "lineargradient",
		"radialgradient", "filter", "metadata", "desc",
	]);
	// SVG shapes count as pictures; the svg element itself is only a container.
	const SHAPES = new Set(["rect", "circle", "ellipse", "path", "polygon", "polyline", "image", "use"]);
	const MEDIA = new Set(["img", "canvas", "video"]);

	const parentOf = (el) => {
		const p = el.parentNode;
		if (p instanceof ShadowRoot) return p.host;
		return p instanceof Element ? p : null;
	};
	const local = (el) => {
		let s = el.localName;
		if (el.id) return `${s}#${el.id}`;
		const p = el.parentNode;
		const same = p ? [...p.children].filter((c) => c.localName === s) : [];
		return same.length > 1 ? `${s}:nth-of-type(${same.indexOf(el) + 1})` : s;
	};
	const selector = (el) => {
		const p = el.parentNode;
		if (p instanceof ShadowRoot) return `${selector(p.host)} >>> ${local(el)}`;
		if (!p || p === document.body || p === document.documentElement) return local(el);
		return `${selector(p)} > ${local(el)}`;
	};
	const svgRoot = (el) => {
		for (let e = el; e; e = parentOf(e)) if (e.localName === "svg" && e.namespaceURI.endsWith("/svg")) {
			let top = e;
			for (let q = parentOf(e); q; q = parentOf(q)) if (q.localName === "svg") top = q;
			return top;
		}
		return null;
	};

	// Whether the element's text runs left to right along upright lines, so a text rect's height
	// is the font box scaled and can be cut down to the ink. Rotation, skew, a vertical flip,
	// vertical writing and per-glyph placement break that.
	const upright = (el) => {
		if (!getComputedStyle(el).writingMode.startsWith("horizontal")) return false;
		const straight = (m) => m.b === 0 && m.c === 0 && m.d > 0;
		if (el instanceof SVGElement) {
			// The transform *attribute* is not in computed style; the screen matrix has it.
			const m = el.getScreenCTM?.();
			if (m && !straight(m)) return false;
		}
		for (let e = el; e; e = parentOf(e)) {
			if (e instanceof SVGElement) {
				if (e.localName === "textPath" || e.hasAttribute("rotate")) return false;
				const listed = (a) => (e.getAttribute(a) || "").trim().split(/[\s,]+/).length > 1;
				if (listed("y") && e.localName !== "svg" || listed("dy")) return false;
			}
			const cs = getComputedStyle(e);
			if (cs.rotate !== "none") return false;
			if (cs.scale !== "none" && parseFloat(cs.scale.split(" ")[1] ?? cs.scale) <= 0) return false;
			if (cs.transform !== "none") {
				const m = new DOMMatrixReadOnly(cs.transform);
				if (!m.is2D || !straight(m)) return false;
			}
		}
		return true;
	};
	const ctx = document.createElement("canvas").getContext("2d");
	const shown = (s, transform) => {
		if (transform === "uppercase") return s.toUpperCase();
		if (transform === "lowercase") return s.toLowerCase();
		if (transform === "capitalize") return s.replace(/(^|\s)(\S)/g, (_, a, b) => a + b.toUpperCase());
		return s;
	};
	// The top and bottom of the string's ink as fractions of the font box height. Measured at
	// 100px because only ratios are used, which covers viewBox and transform scaling.
	const inkSpan = (el, s) => {
		const cs = getComputedStyle(el);
		ctx.font = `${cs.fontStyle === "normal" ? "normal" : "italic"} ${cs.fontWeight} 100px ${cs.fontFamily}`;
		ctx.fontVariantCaps = cs.fontVariantCaps;
		const m = ctx.measureText(shown(s.replace(/\s+/g, " ").trim(), cs.textTransform));
		const height = m.fontBoundingBoxAscent + m.fontBoundingBoxDescent;
		if (!(height > 0)) return null;
		return {
			top: (m.fontBoundingBoxAscent - m.actualBoundingBoxAscent) / height,
			bottom: (m.fontBoundingBoxAscent + m.actualBoundingBoxDescent) / height,
		};
	};

	// Rects of the element's own non-blank text nodes, one per line fragment. Each fragment of a
	// wrapped node gets the ink of the whole string, which is never smaller than its own.
	const textRects = (el) => {
		const out = [];
		let trim;
		for (const n of el.childNodes) {
			if (n.nodeType !== Node.TEXT_NODE || !n.nodeValue.trim()) continue;
			const range = document.createRange();
			range.selectNodeContents(n);
			trim ??= upright(el);
			const span = trim ? inkSpan(el, n.nodeValue) : null;
			for (const r of range.getClientRects()) {
				if (!(r.width > 0 && r.height > 0)) continue;
				if (!span) out.push(r);
				else if (span.bottom > span.top) {
					out.push(new DOMRect(r.left, r.top + span.top * r.height, r.width, (span.bottom - span.top) * r.height));
				}
			}
		}
		return out;
	};
	const bbox = (rs) => ({
		left: Math.min(...rs.map((r) => r.left)),
		top: Math.min(...rs.map((r) => r.top)),
		right: Math.max(...rs.map((r) => r.right)),
		bottom: Math.max(...rs.map((r) => r.bottom)),
		get width() { return this.right - this.left; },
		get height() { return this.bottom - this.top; },
	});

	const items = [];
	// Everything whose outline may cross text. Kept apart from items: a horizontal line has a box
	// of zero height and is still painted.
	const outlines = [];
	const visit = (el, inherited) => {
		if (SKIP.has(el.localName.toLowerCase())) return;
		const cs = getComputedStyle(el);
		if (cs.display === "none") return;
		const opacity = inherited.opacity * parseFloat(cs.opacity);
		if (!(opacity > 0)) return;
		const optOut = inherited.optOut || el.hasAttribute("data-overlap-ok");
		const rect = el.getBoundingClientRect();
		let self = null;
		const visible = !optOut && cs.visibility !== "hidden";
		if (visible) outlines.push({ el, parent: inherited.item });
		if (visible && rect.width > 0 && rect.height > 0) {
			const tag = el.localName;
			const media = MEDIA.has(tag) || (SHAPES.has(tag) && el instanceof SVGElement);
			self = { el, rect, texts: textRects(el), media, parent: inherited.item, sel: selector(el) };
			items.push(self);
		}
		const me = { opacity, optOut, item: self || inherited.item };
		for (const c of el.children) visit(c, me);
		if (el.shadowRoot) for (const c of el.shadowRoot.children) visit(c, me);
	};
	for (const c of document.body.children) visit(c, { opacity: 1, optOut: false, item: null });

	const findings = [];
	const covered = [];
	const pushTo = (list, kind, parts, areaPx) =>
		list.push({
			kind,
			selectors: parts.map((p) => p.sel),
			rects: parts.map((p) => box(p.rect)),
			overlap_area: r1(areaPx),
		});
	const push = (kind, parts, areaPx) => pushTo(findings, kind, parts, areaPx);
	const ancestors = (el) => {
		const list = new Set();
		for (let e = parentOf(el); e; e = parentOf(e)) list.add(e);
		return list;
	};

	// Alpha of a computed colour; unknown forms count as 0 so they never make a cover.
	const alpha = (c) => {
		if (c.startsWith("rgb(")) return 1;
		const m = c.match(/^(?:rgba\([^,]+,[^,]+,[^,]+,|color\([^/]*\/)\s*([\d.]+)(%?)\s*\)$/);
		if (m) return parseFloat(m[1]) / (m[2] ? 100 : 1);
		return /^color\([^/]*\)$/.test(c) ? 1 : 0;
	};
	const FILLED = new Set(["rect", "circle", "ellipse", "path", "polygon", "polyline"]);
	// Paints every pixel of its box at full strength: opacity 1 up the tree, an opaque background
	// (HTML) or fill (SVG shape; never SVG text: it paints only its glyph ink, but hit-testing sees
	// the whole glyph box). Pictures, canvas and video never count.
	const opaque = (el) => {
		const tag = el.localName;
		if (MEDIA.has(tag)) return false;
		for (let e = el; e; e = parentOf(e)) if (getComputedStyle(e).opacity !== "1") return false;
		const cs = getComputedStyle(el);
		if (el instanceof SVGElement) {
			return FILLED.has(tag) && cs.fillOpacity === "1" && alpha(cs.fill) === 1;
		}
		return alpha(cs.backgroundColor) === 1;
	};
	// The 3x3 grid of in-canvas points over each text rect of the item.
	const samples = (a) => {
		const out = [];
		for (const r of a.texts) {
			for (const fx of [0.25, 0.5, 0.75]) for (const fy of [0.25, 0.5, 0.75]) {
				const x = r1(r.left + r.width * fx);
				const y = r1(r.top + r.height * fy);
				if (x < 0 || y < 0 || x >= w || y >= h) continue;
				out.push([x, y]);
			}
		}
		return out;
	};
	// Whether an opaque element is painted above every sampled point of the item's text.
	const isCovered = (a) => {
		const root = a.el.getRootNode();
		let tested = 0;
		for (const [x, y] of samples(a)) {
			const hit = root.elementsFromPoint(x, y);
			const mine = hit.findIndex((e) => e === a.el || a.el.contains(e));
			if (mine < 1) return false;
			const top = hit[0];
			if (top === a.el || a.el.contains(top) || !opaque(top)) return false;
			tested++;
		}
		return tested > 0;
	};

	// Whether an svg fill or stroke shows anything. A paint server (gradient, pattern) counts as
	// showing, the opposite of alpha()'s default: here the doubt must report, not stay silent.
	const paints = (c) => c.startsWith("url(") || alpha(c) > 0;
	// Whether the svg shape m is painted above the text of a at some sampled point.
	const paintedOver = (a, m) => {
		if (!(a.el.compareDocumentPosition(m.el) & Node.DOCUMENT_POSITION_FOLLOWING)) return false;
		const cs = getComputedStyle(m.el);
		const fills = paints(cs.fill) && parseFloat(cs.fillOpacity) > 0;
		const strokes = paints(cs.stroke) && parseFloat(cs.strokeOpacity) > 0 &&
			parseFloat(cs.strokeWidth) > 0;
		if (!fills && !strokes) return false;
		const root = a.el.getRootNode();
		for (const [x, y] of samples(a)) {
			const hit = root.elementsFromPoint(x, y);
			const mine = hit.findIndex((e) => e === a.el || a.el.contains(e));
			const shape = hit.findIndex((e) => e === m.el || m.el.contains(e));
			if (shape >= 0 && (mine < 0 || shape < mine)) return true;
		}
		return false;
	};

	// An svg shape that paints no fill: its bounding box says nothing about what it covers.
	const strokeOnly = (el) => {
		if (!(el instanceof SVGGeometryElement)) return false;
		if (el.localName === "line") return true;
		const cs = getComputedStyle(el);
		return !paints(cs.fill) || !(parseFloat(cs.fillOpacity) > 0);
	};

	const textItems = items.filter((i) => i.texts.length);
	const asText = (i) => ({ sel: i.sel, rect: bbox(i.texts), rects: i.texts });
	const pairArea = (as, bs) => {
		let sum = 0;
		for (const a of as) for (const b of bs) sum += inter(a, b);
		return sum;
	};

	// Text element -> the other elements it already has a finding with, so that one collision is
	// not reported as two kinds.
	const paired = new Map();
	const pair = (text, other) => {
		if (!paired.has(text)) paired.set(text, new Set());
		paired.get(text).add(other);
	};

	// 1 and 2: text over text, text over pictures.
	for (let i = 0; i < textItems.length; i++) {
		const a = textItems[i];
		const aAnc = ancestors(a.el);
		for (let j = i + 1; j < textItems.length; j++) {
			const b = textItems[j];
			if (aAnc.has(b.el) || ancestors(b.el).has(a.el)) continue;
			const sum = pairArea(a.texts, b.texts);
			if (tiny(sum)) continue;
			const [p, q] = [asText(a), asText(b)].sort((x, y) => (x.sel < y.sel ? -1 : x.sel > y.sel ? 1 : 0));
			pushTo(isCovered(a) || isCovered(b) ? covered : findings, "text-text", [p, q], sum);
		}
		for (const m of items) {
			if (!m.media || m.el === a.el || strokeOnly(m.el)) continue;
			if (aAnc.has(m.el) || ancestors(m.el).has(a.el)) continue;
			// Inside one svg only a shape painted after the text (later in tree order) that really
			// paints and sits above a sampled point of the text is compared; labels on their own
			// boxes and shapes beside the text are on purpose.
			const root = svgRoot(a.el);
			if (root && root === svgRoot(m.el) && !paintedOver(a, m)) continue;
			const sum = pairArea(a.texts, [m.rect]);
			if (tiny(sum)) continue;
			pair(a.el, m.el);
			pushTo(isCovered(a) ? covered : findings, "text-media", [asText(a), { sel: m.sel, rect: m.rect }], sum);
		}
	}

	// The outlines, as points along the middle of each painted line: {x, y} on screen, the length
	// `len` of line the point stands for and the line's `width`, all in screen pixels.
	const STEP = 2;
	const MAX_POINTS = 5000;
	const svgOutline = (el) => {
		const cs = getComputedStyle(el);
		const sw = parseFloat(cs.strokeWidth);
		if (!paints(cs.stroke) || !(parseFloat(cs.strokeOpacity) > 0) || !(sw > 0)) return null;
		const m = el.getScreenCTM();
		if (!m) return null;
		const scale = Math.sqrt(Math.abs(m.a * m.d - m.b * m.c));
		const width = cs.vectorEffect === "non-scaling-stroke" ? sw : sw * scale;
		const r = el.getBoundingClientRect();
		const half = width / 2;
		return {
			rect: new DOMRect(r.left - half, r.top - half, r.width + width, r.height + width),
			points: () => {
				const total = el.getTotalLength();
				const n = Math.min(Math.ceil((total * scale) / STEP), MAX_POINTS);
				return Array.from({ length: n }, (_, i) => {
					const p = el.getPointAtLength(((i + 0.5) * total) / n).matrixTransform(m);
					return { x: p.x, y: p.y, len: (total * scale) / n, width };
				});
			},
		};
	};
	// The visible border sides of an element, as {side: width}.
	const borders = (cs) => {
		const out = {};
		for (const side of ["Top", "Right", "Bottom", "Left"]) {
			const width = parseFloat(cs[`border${side}Width`]);
			const style = cs[`border${side}Style`];
			if (width > 0 && style !== "none" && style !== "hidden" && alpha(cs[`border${side}Color`]) > 0) {
				out[side] = width;
			}
		}
		return out;
	};
	const hasBackground = (cs) => cs.backgroundImage !== "none" || alpha(cs.backgroundColor) > 0;
	// A border is an outline only without a background; with one the element is a box.
	const htmlOutline = (el) => {
		const cs = getComputedStyle(el);
		const sides = Object.entries(borders(cs));
		if (!sides.length || hasBackground(cs) || !upright(el)) return null;
		return {
			rect: el.getBoundingClientRect(),
			points: () => {
				const out = [];
				for (const r of el.getClientRects()) {
					for (const [side, width] of sides) {
						const across = side === "Top" || side === "Bottom";
						const total = across ? r.width : r.height;
						const at = {
							Top: r.top + width / 2,
							Bottom: r.bottom - width / 2,
							Left: r.left + width / 2,
							Right: r.right - width / 2,
						}[side];
						const n = Math.min(Math.ceil(total / STEP), MAX_POINTS);
						for (let i = 0; i < n; i++) {
							const along = (across ? r.left : r.top) + ((i + 0.5) * total) / n;
							out.push({ x: across ? along : at, y: across ? at : along, len: total / n, width });
						}
					}
				}
				return out;
			},
		};
	};

	// 3: outlines through text. The browser's hit test decides whether a point of an outline is
	// painted there (dash gaps are not) and whether something opaque is on top of it. Whether the
	// outline is above or below the text does not matter.
	// TEXT_INSET lets an outline that only grazes the edge of a text box pass.
	const TEXT_INSET = 2;
	const painted = (el, x, y) => {
		const hit = el.getRootNode().elementsFromPoint(x, y);
		const at = hit.indexOf(el);
		return at >= 0 && !hit.slice(0, at).some((e) => !el.contains(e) && opaque(e));
	};
	for (const { el } of outlines) {
		const line = el instanceof SVGGeometryElement ? svgOutline(el) : el instanceof HTMLElement ? htmlOutline(el) : null;
		if (!line) continue;
		let points;
		let sel;
		for (const t of textItems) {
			if (t.el === el || ancestors(t.el).has(el) || paired.get(t.el)?.has(el)) continue;
			const rects = t.texts
				.map((r) => ({
					left: r.left + TEXT_INSET,
					top: r.top + TEXT_INSET,
					right: r.right - TEXT_INSET,
					bottom: r.bottom - TEXT_INSET,
				}))
				.filter((r) => inter(r, line.rect) > 0);
			if (!rects.length) continue;
			points ??= line.points().filter((p) => p.x >= 0 && p.y >= 0 && p.x < w && p.y < h);
			let crossed = 0;
			let areaPx = 0;
			for (const p of points) {
				if (!rects.some((r) => p.x > r.left && p.x < r.right && p.y > r.top && p.y < r.bottom)) continue;
				if (!painted(el, p.x, p.y)) continue;
				crossed += p.len;
				areaPx += p.len * p.width;
			}
			// A length, not an area: a thin line through a whole word covers very little.
			if (!(crossed > 0) || crossed < Math.sqrt(minArea)) continue;
			pair(t.el, el);
			sel ??= selector(el);
			pushTo(isCovered(t) ? covered : findings, "stroke-text", [asText(t), { sel, rect: line.rect }], areaPx);
		}
	}

	// 4: text that leaves its visual box. A tight line height alone puts ink a little past the box,
	// more for larger type, so each side may be passed by BOX_SLACK, and top and bottom by
	// BOX_SLACK_EM of the ink height when that is more.
	const BOX_SLACK = 4;
	const BOX_SLACK_EM = 0.15;
	const lostFrom = (t, r) => {
		let lost = 0;
		for (const tr of t.texts) {
			const slack = Math.max(BOX_SLACK, tr.height * BOX_SLACK_EM);
			const grown = {
				left: r.left - BOX_SLACK,
				top: r.top - slack,
				right: r.right + BOX_SLACK,
				bottom: r.bottom + slack,
			};
			lost += area(tr) - inter(tr, grown);
		}
		return lost;
	};
	const spill = (t, el, rect, lost) => {
		const parts = [asText(t)];
		if (el !== t.el) parts.push({ sel: selector(el), rect });
		pushTo(isCovered(t) ? covered : findings, "overflowing-text", parts, lost);
	};
	const scrollsOrClips = (cs) => cs.overflowX !== "visible" || cs.overflowY !== "visible";
	// The box of HTML text is the nearest ancestors (or itself) with a background or a full
	// border; the one it leaves furthest is reported.
	for (const t of textItems) {
		let worst = null;
		for (let e = t.el; e && e !== document.body && e !== document.documentElement; e = parentOf(e)) {
			if (!(e instanceof HTMLElement)) continue;
			const cs = getComputedStyle(e);
			// A clipping element cuts the text off instead; clipped-text reports that.
			if (scrollsOrClips(cs)) break;
			const r = e.getBoundingClientRect();
			if (area(r) > 0 && (hasBackground(cs) || Object.keys(borders(cs)).length === 4)) {
				const lost = lostFrom(t, r);
				if (!tiny(lost) && !paired.get(t.el)?.has(e) && (!worst || lost > worst.lost)) worst = { e, r, lost };
			}
			// Placed on purpose, so the boxes further out are not meant to hold it.
			if (cs.position === "absolute" || cs.position === "fixed") break;
		}
		if (worst) spill(t, worst.e, worst.r, worst.lost);
	}
	// The box of svg text is the smallest filled rect drawn before it, in its svg, that holds its
	// centre or its anchor point (the start, or the end for text-anchor end).
	const filledRects = items.filter((i) => {
		if (i.el.localName !== "rect" || !(i.el instanceof SVGElement)) return false;
		const cs = getComputedStyle(i.el);
		return paints(cs.fill) && parseFloat(cs.fillOpacity) > 0;
	});
	for (const t of textItems) {
		const root = t.el instanceof SVGElement && svgRoot(t.el);
		if (!root) continue;
		const { left, right, top, bottom } = bbox(t.texts);
		const x = (left + right) / 2;
		const y = (top + bottom) / 2;
		// The point the text is written from: text running far past its rect has its centre outside
		// it, but its start (or end) is still in.
		const anchor = getComputedStyle(t.el).textAnchor;
		const inset = Math.min(1, (right - left) / 2);
		const ax = anchor === "end" ? right - inset : anchor === "middle" ? x : left + inset;
		let box = null;
		for (const r of filledRects) {
			if (svgRoot(r.el) !== root) continue;
			if (!(r.el.compareDocumentPosition(t.el) & Node.DOCUMENT_POSITION_FOLLOWING)) continue;
			const holds = (px) => px >= r.rect.left && px <= r.rect.right && y >= r.rect.top && y <= r.rect.bottom;
			if (!holds(x) && !holds(ax)) continue;
			if (!box || area(r.rect) < area(box.rect)) box = r;
		}
		if (!box || paired.get(t.el)?.has(box.el)) continue;
		const lost = lostFrom(t, box.rect);
		if (!tiny(lost)) spill(t, box.el, box.rect, lost);
	}

	// 5: anything partly or wholly outside the canvas; only the outermost such element.
	const off = new Set();
	for (const i of items) {
		const outside = area(i.rect) - inter(i.rect, canvas);
		if (tiny(outside)) continue;
		let inside = false;
		for (let p = i.parent; p; p = p.parent) if (off.has(p)) inside = true;
		if (inside) continue;
		off.add(i);
		push("off-canvas", [i], outside);
	}

	// 6: text cut by an ancestor (or its own box) whose overflow is not visible. A scrolling box
	// counts, since a rendered frame cannot scroll.
	const clips = (v) => v !== "visible";
	for (const t of textItems) {
		let best = null;
		for (let e = t.el; e; e = parentOf(e)) {
			if (!(e instanceof HTMLElement) || e === document.body || e === document.documentElement) continue;
			const cs = getComputedStyle(e);
			const cx = clips(cs.overflowX);
			const cy = clips(cs.overflowY);
			if (!cx && !cy) continue;
			const r = e.getBoundingClientRect();
			const clip = {
				left: cx ? r.left + e.clientLeft : -1e9,
				right: cx ? r.left + e.clientLeft + e.clientWidth : 1e9,
				top: cy ? r.top + e.clientTop : -1e9,
				bottom: cy ? r.top + e.clientTop + e.clientHeight : 1e9,
			};
			let lost = 0;
			for (const tr of t.texts) lost += area(tr) - inter(tr, clip);
			if (!tiny(lost) && (!best || lost > best.lost)) best = { e, lost, r };
		}
		if (best) {
			const parts = [asText(t)];
			if (best.e !== t.el) parts.push({ sel: selector(best.e), rect: best.r });
			push("clipped-text", parts, best.lost);
		}
	}

	// 6b: text rendered smaller than 24px on a 720 high canvas (the floor grows with the canvas
	// height). The size is the computed font size times the scale the text is drawn at: the screen
	// matrix for svg text (viewBox and transform attributes), the CSS transform and scale of each
	// HTML ancestor up to the first svg (foreignObject), whose screen matrix then covers the rest.
	const MIN_FONT = 24;
	const matScale = (m) => Math.sqrt(Math.abs(m.a * m.d - m.b * m.c));
	const drawnScale = (el) => {
		let scale = 1;
		for (let e = el; e; e = parentOf(e)) {
			if (e instanceof SVGElement) return scale * matScale(e.getScreenCTM?.() ?? new DOMMatrix());
			const cs = getComputedStyle(e);
			if (cs.transform !== "none") scale *= matScale(new DOMMatrixReadOnly(cs.transform));
			if (cs.scale !== "none") {
				const [sx, sy = sx] = cs.scale.split(" ").map(parseFloat);
				scale *= Math.sqrt(Math.abs(sx * sy));
			}
		}
		return scale;
	};
	const floor = (MIN_FONT * h) / 720;
	for (const t of textItems) {
		t.size = parseFloat(getComputedStyle(t.el).fontSize) * drawnScale(t.el);
		if (t.size < floor - 0.01) push("small-text", [asText(t)], t.texts.reduce((s, r) => s + area(r), 0));
	}

	// 6c: text whose contrast with its background is below WCAG 2.x SC 1.4.3: 4.5:1, or 3:1 for
	// large text (at least 18pt = 24px, or 14pt = 18.67px and bold, scaled with the canvas height
	// like small-text's floor). Nothing is reported unless the text colour and one opaque background
	// colour are both known: a gradient, picture, canvas, video, blend mode, filter or an
	// element with its own opacity in the way, a background that differs between the sampled
	// points of the text, or a colour form that is not rgb()/srgb, all stay silent. Text shadows
	// are not modelled; text with a stroke is skipped.
	const parseColor = (c) => {
		let m = c.match(/^rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)\s*(?:[,/]\s*([\d.]+)(%?)\s*)?\)$/);
		if (m) {
			const a = m[4] === undefined ? 1 : parseFloat(m[4]) / (m[5] ? 100 : 1);
			return { r: +m[1], g: +m[2], b: +m[3], a };
		}
		m = c.match(/^color\(srgb\s+([\d.e-]+)\s+([\d.e-]+)\s+([\d.e-]+)\s*(?:\/\s*([\d.]+)(%?)\s*)?\)$/);
		if (m) {
			const a = m[4] === undefined ? 1 : parseFloat(m[4]) / (m[5] ? 100 : 1);
			return { r: m[1] * 255, g: m[2] * 255, b: m[3] * 255, a };
		}
		return null;
	};
	const over = (top, base) => ({
		r: top.r * top.a + base.r * (1 - top.a),
		g: top.g * top.a + base.g * (1 - top.a),
		b: top.b * top.a + base.b * (1 - top.a),
		a: 1,
	});
	const chainOpaque = (el) => {
		for (let e = el; e; e = parentOf(e)) if (getComputedStyle(e).opacity !== "1") return false;
		return true;
	};
	const foreground = (t) => {
		const cs = getComputedStyle(t.el);
		let c;
		let a = parseFloat(cs.opacity);
		if (t.el instanceof SVGElement) {
			if (cs.fill.startsWith("url(")) return null;
			if (paints(cs.stroke) && parseFloat(cs.strokeWidth) > 0 && parseFloat(cs.strokeOpacity) > 0) return null;
			c = parseColor(cs.fill);
			a *= parseFloat(cs.fillOpacity);
		} else {
			if (parseFloat(cs.webkitTextStrokeWidth) > 0) return null;
			c = parseColor(cs.webkitTextFillColor);
		}
		const parent = parentOf(t.el);
		if (!c || !(a >= 0) || (parent && !chainOpaque(parent))) return null;
		return { ...c, a: c.a * a };
	};
	// Whether an element paints anything of its own (a background, a fill, a picture).
	const drawsAnything = (e) => {
		if (MEDIA.has(e.localName)) return true;
		const cs = getComputedStyle(e);
		if (e instanceof SVGElement) {
			if (e.localName === "image" || e.localName === "use") return true;
			if (!FILLED.has(e.localName)) return false;
			return (paints(cs.fill) && parseFloat(cs.fillOpacity) > 0) ||
				(paints(cs.stroke) && parseFloat(cs.strokeOpacity) > 0 && parseFloat(cs.strokeWidth) > 0);
		}
		return cs.backgroundImage !== "none" || alpha(cs.backgroundColor) > 0;
	};
	// The one opaque colour behind the text at a point, or null when it cannot be told.
	const backdrop = (t, x, y) => {
		const hit = t.el.getRootNode().elementsFromPoint(x, y);
		const at = hit.indexOf(t.el);
		if (at < 0) return null;
		for (const e of hit.slice(0, at)) if (!t.el.contains(e) && drawsAnything(e)) return null;
		const stack = hit.slice(at);
		const seen = new Set(stack);
		for (let e = parentOf(stack[stack.length - 1]); e; e = parentOf(e)) if (!seen.has(e)) stack.push(e);
		const layers = [];
		let base = null;
		for (const e of stack) {
			const cs = getComputedStyle(e);
			if (MEDIA.has(e.localName)) return null;
			if (cs.mixBlendMode !== "normal" || cs.filter !== "none" || cs.backdropFilter !== "none") return null;
			if (cs.opacity !== "1" && (e !== t.el || alpha(cs.backgroundColor) > 0)) return null;
			let layer = null;
			if (e instanceof SVGElement && e.localName !== "svg") {
				if (e === t.el || e.contains(t.el)) continue;
				if (FILLED.has(e.localName)) {
					if (cs.fill === "none") continue;
					layer = parseColor(cs.fill);
					if (!layer) return null;
					layer.a *= parseFloat(cs.fillOpacity);
				} else if (e.localName === "g" || e.localName === "foreignobject") {
					continue;
				} else {
					return null;
				}
			} else {
				if (cs.backgroundImage !== "none") return null;
				layer = parseColor(cs.backgroundColor);
				if (!layer) return null;
			}
			if (!(layer.a > 0)) continue;
			if (layer.a >= 1) {
				base = layer;
				break;
			}
			layers.push(layer);
		}
		if (!base) return null;
		for (let i = layers.length - 1; i >= 0; i--) base = over(layers[i], base);
		return base;
	};
	const lin = (v) => {
		v /= 255;
		return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
	};
	const luminance = (c) => 0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b);
	const LARGE = 24;
	const LARGE_BOLD = (14 * 96) / 72;
	for (const t of textItems) {
		const fg = foreground(t);
		if (!fg || !(fg.a > 0)) continue;
		let bg = null;
		let known = true;
		for (const [x, y] of samples(t)) {
			const c = backdrop(t, x, y);
			if (!c || (bg && (Math.abs(c.r - bg.r) > 0.5 || Math.abs(c.g - bg.g) > 0.5 || Math.abs(c.b - bg.b) > 0.5))) {
				known = false;
				break;
			}
			bg = c;
		}
		if (!known || !bg) continue;
		const l1 = luminance(over(fg, bg));
		const l2 = luminance(bg);
		const ratio = (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
		const bold = parseInt(getComputedStyle(t.el).fontWeight, 10) >= 700;
		const scale = h / 720;
		const large = t.size >= LARGE * scale - 0.01 || (bold && t.size >= LARGE_BOLD * scale - 0.01);
		if (ratio < (large ? 3 : 4.5) - 1e-6) {
			push("low-contrast", [asText(t)], t.texts.reduce((s, r) => s + area(r), 0));
		}
	}

	// 7: an svg shape whose geometry, stroke included, falls outside an outermost svg that clips
	// (esker sets overflow visible, so this needs a scene to turn clipping back on). The stroke is
	// estimated as half the stroke width times the CTM scale on every side; miter spikes, markers
	// and vector-effect non-scaling-stroke are not modelled. Nested svg elements are not checked.
	for (const s of items) {
		if (!(s.el instanceof SVGElement) || !SHAPES.has(s.el.localName)) continue;
		const root = svgRoot(s.el);
		if (!root) continue;
		const rcs = getComputedStyle(root);
		const clipX = rcs.overflowX !== "visible";
		const clipY = rcs.overflowY !== "visible";
		if (!clipX && !clipY) continue;
		const cs = getComputedStyle(s.el);
		let half = 0;
		if (cs.stroke !== "none") {
			const sw = parseFloat(cs.strokeWidth);
			const m = s.el.getScreenCTM();
			const scale = m ? Math.sqrt(Math.abs(m.a * m.d - m.b * m.c)) : 1;
			if (sw > 0) half = (sw * scale) / 2;
		}
		const p = {
			left: s.rect.left - half,
			top: s.rect.top - half,
			right: s.rect.right + half,
			bottom: s.rect.bottom + half,
		};
		const rr = root.getBoundingClientRect();
		const clip = {
			left: clipX ? rr.left : -1e9,
			right: clipX ? rr.right : 1e9,
			top: clipY ? rr.top : -1e9,
			bottom: clipY ? rr.bottom : 1e9,
		};
		const lost = area(p) - inter(p, clip);
		if (tiny(lost)) continue;
		push("clipped-shape", [s, { sel: selector(root), rect: rr }], lost);
	}

	const order = (a, b) =>
		a.kind !== b.kind
			? (a.kind < b.kind ? -1 : 1)
			: (a.selectors.join("\n") < b.selectors.join("\n") ? -1 : a.selectors.join("\n") > b.selectors.join("\n") ? 1 : 0);
	findings.sort(order);
	covered.sort(order);
	return JSON.stringify({ findings, covered });
})
