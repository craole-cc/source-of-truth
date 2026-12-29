(() => {
	document.documentElement.classList.add("js");

	const openButton = document.getElementById("menuOpenBtn");
	const drawer = document.getElementById("mobileDrawer");
	const navLayout = window.matchMedia("(min-width: 640px)");
	const desktopLayout = window.matchMedia("(min-width: 900px)");

	if (openButton && drawer) {
		const setDrawerOpen = (open, restoreFocus = false) => {
			drawer.classList.toggle("is-open", open);
			drawer.setAttribute("aria-hidden", String(!open));
			drawer.inert = !open;
			openButton.setAttribute("aria-expanded", String(open));
			if (restoreFocus) openButton.focus();
		};
		setDrawerOpen(false);
		openButton.addEventListener("click", () =>
			setDrawerOpen(!drawer.classList.contains("is-open")),
		);
		drawer.querySelectorAll("a[href]").forEach((link) => {
			link.addEventListener("click", () => setDrawerOpen(false));
		});
		document.addEventListener("keydown", (event) => {
			if (event.key === "Escape" && drawer.classList.contains("is-open")) {
				event.preventDefault();
				setDrawerOpen(false, true);
			}
		});
		navLayout.addEventListener("change", () => {
			if (navLayout.matches) setDrawerOpen(false);
		});
	}

	const hoodDrawers = document.querySelectorAll(".hood-drawer");
	if (hoodDrawers.length > 0) {
		const syncHoodDrawers = () => {
			hoodDrawers.forEach((drawer) => {
				drawer.open = desktopLayout.matches;
			});
		};
		syncHoodDrawers();
		desktopLayout.addEventListener("change", syncHoodDrawers);
	}

	const copyButtons = document.querySelectorAll(".cmd-copy-btn[data-copy]");
	if (copyButtons.length > 0) {
		const status = document.createElement("span");
		status.className = "visually-hidden";
		status.setAttribute("role", "status");
		status.setAttribute("aria-live", "polite");
		status.setAttribute("aria-atomic", "true");
		document.body.append(status);

		const announce = (message) => {
			status.textContent = "";
			window.requestAnimationFrame(() => {
				status.textContent = message;
			});
		};

		const copyText = async (text) => {
			if (navigator.clipboard && window.isSecureContext) {
				try {
					await navigator.clipboard.writeText(text);
					return;
				} catch {
					// Try the selection-based fallback when clipboard permission is denied.
				}
			}

			if (typeof document.execCommand !== "function") {
				throw new Error("Clipipboard access is unavailable");
			}

			const temporaryInput = document.createElement("textarea");
			const previouslyFocused = document.activeElement;
			temporaryInput.value = text;
			temporaryInput.setAttribute("readonly", "");
			temporaryInput.style.position = "fixed";
			temporaryInput.style.opacity = "0";
			temporaryInput.style.pointerEvents = "none";
			let copied = false;
			try {
				document.body.append(temporaryInput);
				temporaryInput.select();
				copied = document.execCommand("copy");
			} finally {
				temporaryInput.remove();
				if (previouslyFocused instanceof HTMLElement) previouslyFocused.focus();
			}
			if (!copied) throw new Error("Clipboard copy failed");
		};

		copyButtons.forEach((button) => {
			button.addEventListener("click", async () => {
				const command = button.dataset.copy;
				if (!command) return;

				try {
					await copyText(command);
					announce("Command copied to clipboard.");
				} catch {
					announce("Copy failed. Select and copy the command text.");
				}
			});
		});
	}
})();

/* ==========================================================================
   Homepage redesign interactions (ported from the .docs/design React
   components to vanilla JS; server-rendered defaults live in Rust).
   ========================================================================== */
(() => {
	"use strict";

	const $ = (selector, root = document) => root.querySelector(selector);
	const $$ = (selector, root = document) => [
		...root.querySelectorAll(selector),
	];

	const parseJsonBlock = (id) => {
		const el = document.getElementById(id);
		if (!el) return null;
		try {
			return JSON.parse(el.textContent || "null");
		} catch {
			return null;
		}
	};

	const escapeHtml = (value) =>
		String(value)
			.replaceAll("&", "&amp;")
			.replaceAll("<", "&lt;")
			.replaceAll(">", "&gt;")
			.replaceAll('"', "&quot;");

	const copyText = async (text) => {
		if (navigator.clipboard && window.isSecureContext) {
			try {
				await navigator.clipboard.writeText(text);
				return;
			} catch {
				// Fall through to the selection-based fallback.
			}
		}
		if (typeof document.execCommand !== "function") {
			throw new Error("Clipboard access is unavailable");
		}
		const temporaryInput = document.createElement("textarea");
		const previouslyFocused = document.activeElement;
		temporaryInput.value = text;
		temporaryInput.setAttribute("readonly", "");
		temporaryInput.style.position = "fixed";
		temporaryInput.style.opacity = "0";
		temporaryInput.style.pointerEvents = "none";
		let copied = false;
		try {
			document.body.append(temporaryInput);
			temporaryInput.select();
			copied = document.execCommand("copy");
		} finally {
			temporaryInput.remove();
			if (previouslyFocused instanceof HTMLElement) previouslyFocused.focus();
		}
		if (!copied) throw new Error("Clipboard copy failed");
	};

	const ICONS = {
		check:
			'<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="h-3.5 w-3.5 shrink-0" aria-hidden="true"><path d="M20 6 9 17l-5-5"></path></svg>',
		checkCircle:
			'<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="h-4 w-4" aria-hidden="true"><path d="M21.801 10A10 10 0 1 1 17 3.335"></path><circle cx="12" cy="12" r="10"></circle><path d="m9 12 5 4 2-2"></path></svg>',
		alertTriangle:
			'<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="h-4 w-4" aria-hidden="true"><path d="m10.29 3.86 8.2 14.14a2 2 0 0 1-1.72 3H7.23a2 2 0 0 1-1.72-3l8.2-14.14a2 2 0 0 1 3.58 0Z"></path><path d="M12 9v4"></path><path d="M12 17h.01"></path></svg>',
		lock: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="h-3.5 w-3.5 shrink-0 text-paper/40" aria-label="Not accessible"><rect x="4" y="11" width="16" height="10" rx="2"></rect><path d="M8 11V7a4 4 0 0 1 8 0v4"></path></svg>',
		eyeOff:
			'<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="mt-0.5 h-3 w-3 shrink-0" aria-hidden="true"><path d="M10.733 5.076a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 9.5 5.652"></path><path d="M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 9.5-5.654 10.75 10.75 0 0 1 9.5-5.652Z"></path><path d="M9.88 9.88a3 3 0 0 1 4.24 4.24"></path><path d="M7.5 5.3a10.7 10.7 0 0 1 1.7-1.1"></path><path d="M2 2l20 20"></path><path d="M17.7 5.3a10.8 10.8 0 0 1 8.4 8.4"></path></svg>',
		externalLink:
			'<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="h-3 w-3" aria-hidden="true"><path d="M15 3h6v6"></path><path d="M10 14 21 3"></path><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"></path></svg>',
	};

	/* ---------- Reveal on scroll ---------- */
	const revealEls = $$(".reveal");
	if (revealEls.length > 0 && "IntersectionObserver" in window) {
		const observer = new IntersectionObserver(
			(entries) => {
				for (const entry of entries) {
					if (entry.isIntersecting) {
						entry.target.classList.add("is-visible");
						observer.unobserve(entry.target);
					}
				}
			},
			{ threshold: 0.08 },
		);
		revealEls.forEach((el) => observer.observe(el));
	} else {
		revealEls.forEach((el) => el.classList.add("is-visible"));
	}

	/* ---------- Hero instrument: mode toggle + sight-lines + copy ---------- */
	const instrument = document.getElementById("hero-instrument");
	if (instrument) {
		const measureSightlines = () => {
			const stage = document.getElementById("hero-stage");
			const svg = document.getElementById("hero-sightlines");
			const sourceSlot = document.getElementById("hero-source-slot");
			if (!stage || !svg || !sourceSlot || stage.clientWidth === 0) return;
			const stageRect = stage.getBoundingClientRect();
			const sourceRect = sourceSlot.getBoundingClientRect();
			const x1 = sourceRect.right - stageRect.left;
			const y1 = sourceRect.top + sourceRect.height / 2 - stageRect.top;
			const groups = $$("g", svg);
			const seats = $$(".hero-seat", stage);
			seats.forEach((seat, index) => {
				const group = groups[index];
				if (!group) return;
				const rect = seat.getBoundingClientRect();
				const x2 = rect.left - stageRect.left;
				const y2 = rect.top + rect.height / 2 - stageRect.top;
				const dx = Math.max(48, (x2 - x1) * 0.45);
				const d = `M ${x1} ${y1} C ${x1 + dx} ${y1}, ${x2 - dx} ${y2}, ${x2} ${y2}`;
				const glow = $(".sightline-glow", group);
				const flow = $(".sightline-flow", group);
				const dot = $(".sightline-dot", group);
				if (glow) glow.setAttribute("d", d);
				if (flow) flow.setAttribute("d", d);
				if (dot) {
					dot.setAttribute("cx", String(x2));
					dot.setAttribute("cy", String(y2));
				}
			});
		};

		const setMode = (mode) => {
			instrument.dataset.mode = mode;
			$$("[data-hero-mode-btn]", instrument).forEach((btn) => {
				btn.setAttribute(
					"aria-pressed",
					String(btn.dataset.heroModeBtn === mode),
				);
			});
			if (mode === "sot") {
				// Let the satellite transition settle before measuring endpoints.
				window.setTimeout(measureSightlines, 560);
			}
		};

		$$("[data-hero-mode-btn]", instrument).forEach((btn) => {
			btn.addEventListener("click", () => setMode(btn.dataset.heroModeBtn));
		});
		$("[data-hero-flip]", instrument)?.addEventListener("click", () => {
			setMode(instrument.dataset.mode === "sot" ? "zero" : "sot");
		});

		measureSightlines();
		if (document.fonts?.ready) document.fonts.ready.then(measureSightlines);
		window.addEventListener("resize", measureSightlines);
		window.addEventListener("load", measureSightlines);

		const copyBtn = document.getElementById("hero-copy-btn");
		const live = document.getElementById("hero-copy-live");
		if (copyBtn) {
			let revertTimer = null;
			copyBtn.addEventListener("click", async () => {
				try {
					await copyText(copyBtn.dataset.copy || "");
				} catch {
					return;
				}
				const copyIcon = $(".copy-icon", copyBtn);
				const checkIcon = $(".check-icon", copyBtn);
				if (copyIcon) copyIcon.hidden = true;
				if (checkIcon) checkIcon.hidden = false;
				if (copyBtn.dataset.copiedLabel) {
					copyBtn.setAttribute("aria-label", copyBtn.dataset.copiedLabel);
					copyBtn.setAttribute("title", copyBtn.dataset.copiedLabel);
				}
				if (live && copyBtn.dataset.liveText)
					live.textContent = copyBtn.dataset.liveText;
				window.clearTimeout(revertTimer);
				revertTimer = window.setTimeout(() => {
					if (copyIcon) copyIcon.hidden = false;
					if (checkIcon) checkIcon.hidden = true;
					if (live) live.textContent = "";
				}, 2200);
			});
		}
	}

	/* ---------- Ledger inspect dispatch (shared by all sections) ---------- */
	const inspectLedger = (payload) => {
		if (!payload) return;
		const focus = { bucket: "all", category: "all", query: "", ref: null };
		if (
			payload === "working" ||
			payload === "fixture" ||
			payload === "notshipped"
		) {
			focus.bucket = payload;
		} else if (payload.startsWith("category:")) {
			focus.category = payload.slice("category:".length);
		} else if (payload.startsWith("query:")) {
			focus.query = payload.slice("query:".length);
		} else if (/^L-\d+$/.test(payload)) {
			focus.ref = payload;
			focus.query = payload;
		} else {
			focus.query = payload;
		}
		applyLedgerFocus(focus);
		const row = focus.ref
			? document.querySelector(`[data-ledger-ref="${focus.ref}"]`)
			: null;
		const target = row || document.getElementById("ledger");
		target?.scrollIntoView({
			behavior: "smooth",
			block: row ? "center" : "start",
		});
	};

	document.addEventListener("click", (event) => {
		const trigger = event.target.closest?.("[data-inspect]");
		if (trigger) inspectLedger(trigger.dataset.inspect);
	});

	/* ---------- Anatomy: vault explorer ---------- */
	const anatomyFiles = parseJsonBlock("anatomy-data");
	if (Array.isArray(anatomyFiles) && anatomyFiles.length > 0) {
		const REQUIRED_FIELDS = [
			"id",
			"type",
			"title",
			"created",
			"modified",
			"author",
			"source_tool",
			"visibility",
			"lifecycle",
			"tags",
		];
		const ALLOWED_TYPES = [
			"fact",
			"preference",
			"decision",
			"project",
			"person",
			"procedure",
			"rule",
			"skill",
		];

		const unquote = (raw) => {
			const t = String(raw).trim();
			if (
				(t.startsWith('"') && t.endsWith('"') && t.length >= 2) ||
				(t.startsWith("'") && t.endsWith("'") && t.length >= 2)
			) {
				return t.slice(1, -1);
			}
			return t;
		};

		const parseInlineList = (raw) => {
			if (!raw) return [];
			const t = raw.trim();
			if (!t.startsWith("[") || !t.endsWith("]")) return [];
			const inner = t.slice(1, -1).trim();
			if (!inner) return [];
			return inner
				.split(",")
				.map((s) => unquote(s.trim()))
				.filter(Boolean);
		};

		const parseFrontmatter = (markdown) => {
			const normalized = markdown.replaceAll("\r\n", "\n");
			const lines = normalized.split("\n");
			const fields = {};
			if ((lines[0] || "").trim() !== "---") {
				return {
					fields,
					body: normalized.trim(),
					hasBlock: false,
					closed: false,
				};
			}
			let closingIndex = -1;
			for (let i = 1; i < lines.length; i++) {
				if (lines[i].trim() === "---") {
					closingIndex = i;
					break;
				}
				if (!/^\s/.test(lines[i])) {
					const match = lines[i].match(
						/^([A-Za-z_][A-Za-z0-9_-]*)\s*:\s*(.*)$/,
					);
					if (match) fields[match[1]] = match[2].trim();
				}
			}
			if (closingIndex === -1) {
				return { fields, body: "", hasBlock: true, closed: false };
			}
			const body = lines
				.slice(closingIndex + 1)
				.join("\n")
				.trim();
			return { fields, body, hasBlock: true, closed: true };
		};

		// Port of the design's validateEntry (src/utils/validateEntry.ts).
		const validateEntry = (markdown) => {
			const parsed = parseFrontmatter(markdown);
			const errors = [];
			const { fields } = parsed;
			if (!parsed.hasBlock || !parsed.closed) {
				errors.push(
					"Missing YAML frontmatter block. Wrap metadata between an opening --- line and a closing --- line.",
				);
				return { errors, fields, body: parsed.body };
			}
			for (const key of REQUIRED_FIELDS) {
				if (!(key in fields) || fields[key].trim() === "") {
					errors.push(`Missing required field \`${key}\`.`);
				}
			}
			if (fields.id && !/^[a-z0-9]+(-[a-z0-9]+)*$/.test(unquote(fields.id))) {
				errors.push(
					`id "${unquote(fields.id)}" is not lowercase, hyphen-separated type-slug format.`,
				);
			}
			if (fields.type) {
				const t = unquote(fields.type);
				if (!ALLOWED_TYPES.includes(t)) {
					errors.push(
						`type "${t}" is not supported (expected memory types, rule, or skill).`,
					);
				} else if (t === "rule") {
					if (!fields.summary || unquote(fields.summary).length === 0) {
						errors.push("Rules require a non-empty one-line `summary`.");
					}
					if (!fields.scope || !fields.scope.includes("{")) {
						errors.push(
							"Rules require a `scope` mapping (for example {languages: [rust]}).",
						);
					}
					const v = Number(unquote(fields.version ?? ""));
					if (
						!fields.version ||
						!/^\d+$/.test(unquote(fields.version)) ||
						!Number.isInteger(v) ||
						v <= 0
					) {
						errors.push("Rules require a positive integer `version`.");
					}
				} else if (t === "skill") {
					if (!fields.description || unquote(fields.description).length === 0) {
						errors.push("Skills require a non-empty one-line `description`.");
					}
					for (const listKey of ["tools", "agents", "secrets"]) {
						const raw = fields[listKey];
						if (
							!raw ||
							!raw.trim().startsWith("[") ||
							!raw.trim().endsWith("]")
						) {
							errors.push(
								`Skills require \`${listKey}\` as a YAML list (use [] when empty).`,
							);
						}
					}
					const v = Number(unquote(fields.version ?? ""));
					if (
						!fields.version ||
						!/^\d+$/.test(unquote(fields.version)) ||
						!Number.isInteger(v) ||
						v <= 0
					) {
						errors.push("Skills require a positive integer `version`.");
					}
					if (
						fields.status &&
						!["draft", "active", "deprecated"].includes(unquote(fields.status))
					) {
						errors.push(
							`Skill status "${unquote(fields.status)}" must be draft, active, or deprecated.`,
						);
					}
				}
			}
			if (
				fields.visibility &&
				!["public", "internal", "private"].includes(unquote(fields.visibility))
			) {
				errors.push(
					`visibility "${unquote(fields.visibility)}" is invalid — allowed values are public, internal, private.`,
				);
			}
			if (
				fields.lifecycle &&
				!["draft", "active", "superseded", "expired"].includes(
					unquote(fields.lifecycle),
				)
			) {
				errors.push(
					`lifecycle "${unquote(fields.lifecycle)}" is invalid — allowed values are draft, active, superseded, expired.`,
				);
			}
			for (const dateKey of ["created", "modified"]) {
				if (
					fields[dateKey] &&
					!/^\d{4}-\d{2}-\d{2}$/.test(unquote(fields[dateKey]))
				) {
					errors.push(`\`${dateKey}\` must use YYYY-MM-DD date format.`);
				}
			}
			if (
				fields.tags &&
				(!fields.tags.trim().startsWith("[") ||
					!fields.tags.trim().endsWith("]"))
			) {
				errors.push(
					"`tags` must be a YAML list, e.g. [release, database] (or []).",
				);
			}
			for (const item of parseInlineList(fields.secrets)) {
				if (item.includes("=")) {
					errors.push(
						`secrets entry "${item}" looks like a KEY=value assignment. secrets lists name identifiers only — never values.`,
					);
				}
			}
			return { errors, fields, body: parsed.body };
		};

		const renderInlineHtml = (text) => {
			const parts = text.split(/(\*\*[^*]+\*\*|`[^`]+`|\[\[[^\]]+\]\])/g);
			return parts
				.map((part) => {
					if (part.startsWith("**") && part.endsWith("**")) {
						return `<strong class="font-semibold text-ink">${escapeHtml(part.slice(2, -2))}</strong>`;
					}
					if (part.startsWith("`") && part.endsWith("`")) {
						return `<code class="rounded bg-ink/[0.07] px-1 py-0.5 font-mono text-[0.85em] text-ink">${escapeHtml(part.slice(1, -1))}</code>`;
					}
					if (part.startsWith("[[") && part.endsWith("]]")) {
						return `<span class="rounded bg-brand-teal/10 px-1.5 py-0.5 font-mono text-[0.8em] text-brand-teal">${escapeHtml(part)}</span>`;
					}
					return `<span>${escapeHtml(part)}</span>`;
				})
				.join("");
		};

		const visDotClass = (vis) => {
			if (vis === "public") return "bg-brand-teal";
			if (vis === "internal") return "bg-ink";
			return "bg-brand-amber";
		};

		const previewHtml = (markdown) => {
			const { fields, body } = validateEntry(markdown);
			const typeLabel = escapeHtml(unquote(fields.type || "entry"));
			const visibility = unquote(fields.visibility || "—");
			const lifecycle = escapeHtml(unquote(fields.lifecycle || "—"));
			const title = escapeHtml(unquote(fields.title || "Untitled entry"));
			const id = escapeHtml(unquote(fields.id || "missing"));
			const writtenBy = `${escapeHtml(unquote(fields.author || "—"))} (${escapeHtml(unquote(fields.source_tool || "—"))})`;
			const createdModified = `${escapeHtml(unquote(fields.created || "—"))} / ${escapeHtml(unquote(fields.modified || "—"))}`;
			const tagsValue = escapeHtml(
				(fields.tags ? unquote(fields.tags) : "[]").replace(/[\[\]]/g, "") ||
					"none",
			);
			const summary = fields.summary
				? `<p class="mt-4 rounded-lg border-l-2 border-brand-teal bg-brand-teal/[0.05] px-3 py-2 text-[13px] font-medium text-ink">${escapeHtml(unquote(fields.summary))}</p>`
				: "";
			const bodyHtml = body
				.split("\n")
				.map((line) => {
					const t = line.trim();
					if (!t) return '<div class="h-2"></div>';
					if (t.startsWith("# ")) {
						return `<h4 class="pt-1 font-display text-lg font-semibold text-ink">${escapeHtml(t.slice(2))}</h4>`;
					}
					if (t.startsWith("- ")) {
						return `<div class="flex gap-2.5 pl-1"><span class="text-brand-teal">•</span><span>${renderInlineHtml(t.slice(2))}</span></div>`;
					}
					return `<p>${renderInlineHtml(t)}</p>`;
				})
				.join("");
			return `<div class="flex flex-wrap items-center gap-2">
				<span class="rounded bg-brand-teal/10 px-2 py-0.5 font-mono text-[10px] font-semibold uppercase tracking-wider text-brand-teal">${typeLabel}</span>
				<span class="inline-flex items-center gap-1.5 rounded bg-ink/5 px-2 py-0.5 font-mono text-[10px] text-ink"><span class="h-1.5 w-1.5 rounded-full ${visDotClass(visibility)}"></span>${escapeHtml(visibility)}</span>
				<span class="rounded border border-ink/10 px-2 py-0.5 font-mono text-[10px] text-stone-ink">${lifecycle}</span>
			</div>
			<h3 class="mt-4 font-display text-2xl font-bold tracking-tight text-ink sm:text-3xl">${title}</h3>
			<p class="mt-1 font-mono text-[11px] text-muted-ink">id: ${id}</p>
			<div class="mt-5 grid grid-cols-2 gap-3 rounded-xl border border-ink/10 bg-paper p-3.5 sm:grid-cols-3">
				<div><p class="font-mono text-[9.5px] uppercase tracking-wider text-muted-ink">Written by</p><p class="mt-1 font-mono text-[11px] leading-snug text-ink">${writtenBy}</p></div>
				<div><p class="font-mono text-[9.5px] uppercase tracking-wider text-muted-ink">Created / modified</p><p class="mt-2 font-mono text-[11px] leading-snug text-ink">${createdModified}</p></div>
				<div><p class="font-mono text-[9.5px] uppercase tracking-wider text-muted-ink">Tags</p><p class="mt-2 font-mono text-[11px] leading-snug text-ink">${tagsValue}</p></div>
			</div>
			${summary}
			<div class="mt-4 space-y-1.5 text-[14px] leading-relaxed text-ink/90">${bodyHtml}</div>`;
		};

		const READOUT_FOOTER =
			'<p class="mt-2.5 border-t border-ink/[0.06] pt-2.5 font-mono text-[10px] leading-relaxed text-muted-ink">Browser demonstration only. Real validation runs in-process in Rust: <code class="text-ink">cargo run -p xtask --bin validate-vault</code>. Checks catch known patterns — never put secrets in the vault.</p>';

		const anatomyPath = document.getElementById("anatomy-path");
		const anatomyOrigin = document.getElementById("anatomy-origin");
		const anatomyBlurb = document.getElementById("anatomy-blurb");
		const textarea = document.getElementById("anatomy-textarea");
		const rawPane = document.getElementById("anatomy-raw");
		const renderedPane = document.getElementById("anatomy-rendered");
		const previewEl = document.getElementById("anatomy-preview");
		const readout = document.getElementById("anatomy-readout");
		const viewRawBtn = document.getElementById("anatomy-view-raw");
		const viewRenderedBtn = document.getElementById("anatomy-view-rendered");
		const injectBtn = document.getElementById("anatomy-inject");
		const resetBtn = document.getElementById("anatomy-reset");
		const validateBtn = document.getElementById("anatomy-validate");

		const initialBtn = $('[data-anatomy-file][aria-pressed="true"]');
		let selected =
			anatomyFiles.find((f) => f.key === initialBtn?.dataset.anatomyFile) ||
			anatomyFiles[0];
		let draft = selected.content;
		let checkedContent = selected.content;
		let dirty = false;
		let viewMode = "raw";

		const renderReadout = () => {
			if (!readout) return;
			const result = validateEntry(checkedContent);
			const base = "border-t px-4 py-4 sm:px-5";
			if (dirty) {
				readout.className = `${base} anatomy-readout-dirty`;
				readout.innerHTML = `<div class="flex flex-wrap items-center justify-between gap-2">
					<p class="flex items-center gap-2 font-display text-[13px] font-medium text-brand-amber">${ICONS.alertTriangle} Unsaved edits in demo buffer — press Validate to re-check.</p>
					<button type="button" data-anatomy-discard class="font-mono text-[11px] text-stone-ink underline underline-offset-4 hover:text-ink">Discard demo edits</button>
				</div>${READOUT_FOOTER}`;
				return;
			}
			if (result.errors.length === 0) {
				readout.className = `${base} border-brand-teal/20 bg-brand-teal/[0.05]`;
				const typeName = unquote(result.fields.type || "");
				const metaSuffix =
					typeName === "skill" || typeName === "rule"
						? ` · ${escapeHtml(typeName)} fields`
						: "";
				readout.innerHTML = `<div class="flex flex-wrap items-start justify-between gap-3">
					<div>
						<p class="flex items-center gap-2 font-display text-[13.5px] font-semibold text-brand-teal">${ICONS.checkCircle} Demo schema check passed — 0 issues</p>
						<p class="mt-1 font-mono text-[11px] text-stone-ink">Required fields · type rules · visibility · lifecycle${metaSuffix}</p>
					</div>
					<span class="inline-flex items-center gap-1 font-mono text-[10px] text-muted-ink">${ICONS.check} checked in browser</span>
				</div>${READOUT_FOOTER}`;
				return;
			}
			readout.className = `${base} anatomy-readout-error`;
			const count = result.errors.length;
			readout.innerHTML = `<div>
				<p class="anatomy-err-title flex items-center gap-2 font-display text-[13.5px] font-semibold">${ICONS.alertTriangle} Validation failed — ${count} ${count === 1 ? "issue" : "issues"} found</p>
				<ul class="mt-2 space-y-1.5">
					${result.errors.map((err) => `<li class="anatomy-err-body flex items-start gap-2 text-[12.5px] leading-relaxed"><span class="anatomy-err-title font-mono text-[11px] font-bold">→</span><span>${escapeHtml(err)}</span></li>`).join("")}
				</ul>
			</div>${READOUT_FOOTER}`;
		};

		const syncResetVisibility = () => {
			if (resetBtn) resetBtn.hidden = draft === selected.content;
		};

		const renderPreview = () => {
			if (previewEl) previewEl.innerHTML = previewHtml(draft);
		};

		const shortName = (name) => name.replace(/^\d{4}-\d{2}-\d{2}-/, "");

		const fileButtonClasses = (file, isSelected) => {
			const button = isSelected
				? "group flex w-full items-center justify-between gap-2 rounded-lg bg-ink px-2.5 py-2 text-left text-paper shadow-sm transition-all"
				: "group flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-left text-stone-ink transition-all hover:bg-ink/[0.05] hover:text-ink";
			const dot =
				file.origin === "synthetic"
					? isSelected
						? "h-2 w-2 shrink-0 rounded-full border border-brand-gold bg-transparent"
						: "h-2 w-2 shrink-0 rounded-full border border-brand-amber bg-transparent"
					: isSelected
						? "h-2 w-2 shrink-0 rounded-full bg-brand-north"
						: "h-2 w-2 shrink-0 rounded-full bg-brand-teal";
			const name = isSelected
				? "block truncate font-mono text-[11.5px] text-paper"
				: "block truncate font-mono text-[11.5px] text-ink";
			const sub = isSelected
				? "block font-mono text-[9.5px] text-paper/60"
				: "block font-mono text-[9.5px] text-muted-ink";
			const badge =
				file.origin === "synthetic"
					? isSelected
						? "shrink-0 rounded bg-brand-gold/20 px-1.5 py-0.5 font-mono text-[8.5px] uppercase tracking-wider text-brand-gold"
						: "shrink-0 rounded bg-brand-amber/10 px-1.5 py-0.5 font-mono text-[8.5px] uppercase tracking-wider text-brand-amber"
					: isSelected
						? "shrink-0 rounded bg-brand-north/15 px-1.5 py-0.5 font-mono text-[8.5px] uppercase tracking-wider text-brand-north"
						: "shrink-0 rounded bg-brand-teal/10 px-1.5 py-0.5 font-mono text-[8.5px] uppercase tracking-wider text-brand-teal";
			return { button, dot, name, sub, badge };
		};

		const syncFileButtons = () => {
			$$("[data-anatomy-file]").forEach((btn) => {
				const file = anatomyFiles.find(
					(f) => f.key === btn.dataset.anatomyFile,
				);
				if (!file) return;
				const isSelected = file.key === selected.key;
				const c = fileButtonClasses(file, isSelected);
				btn.className = c.button;
				btn.setAttribute("aria-pressed", String(isSelected));
				const dot = $(".rounded-full", btn);
				// Rebuild inner content to keep dot/name/sub/badge classes in sync.
				btn.innerHTML = `<span class="flex min-w-0 items-center gap-2">
					<span class="${c.dot}"></span>
					<span class="min-w-0">
						<span class="${c.name}">${escapeHtml(shortName(file.name))}</span>
						<span class="${c.sub}">${escapeHtml(file.subpath)}</span>
					</span>
				</span>
				<span class="${c.badge}">${file.origin === "synthetic" ? "Synth" : "Repo"}</span>`;
				void dot;
			});
		};

		const syncOrigin = () => {
			if (!anatomyOrigin) return;
			if (selected.origin === "synthetic") {
				anatomyOrigin.innerHTML =
					'<span class="rounded-md border border-brand-amber/30 bg-brand-amber/10 px-2.5 py-1 font-mono text-[10px] font-semibold uppercase tracking-wider text-brand-amber">Synthetic</span>';
			} else {
				anatomyOrigin.innerHTML = `<a href="${escapeHtml(selected.githubUrl)}" target="_blank" rel="noreferrer" class="inline-flex items-center gap-1.5 rounded-md border border-brand-teal/30 bg-brand-teal/10 px-2.5 py-1 font-mono text-[10px] font-semibold uppercase tracking-wider text-brand-teal transition-colors hover:bg-brand-teal hover:text-white">Verify on GitHub ${ICONS.externalLink}</a>`;
			}
		};

		const setViewMode = (mode) => {
			viewMode = mode;
			if (rawPane) rawPane.hidden = mode !== "raw";
			if (renderedPane) renderedPane.hidden = mode !== "rendered";
			const activeCls =
				"rounded-md bg-deep px-3 py-1.5 font-display text-[12px] font-medium text-paper transition-colors";
			const idleCls =
				"rounded-md px-3 py-1.5 font-display text-[12px] font-medium text-stone-ink transition-colors hover:text-ink";
			if (viewRawBtn) {
				viewRawBtn.className = mode === "raw" ? activeCls : idleCls;
				viewRawBtn.setAttribute("aria-pressed", String(mode === "raw"));
			}
			if (viewRenderedBtn) {
				viewRenderedBtn.className = mode === "rendered" ? activeCls : idleCls;
				viewRenderedBtn.setAttribute(
					"aria-pressed",
					String(mode === "rendered"),
				);
			}
			if (mode === "rendered") renderPreview();
		};

		const resetFile = () => {
			draft = selected.content;
			checkedContent = selected.content;
			dirty = false;
			if (textarea) textarea.value = draft;
			syncResetVisibility();
			renderPreview();
			renderReadout();
		};

		const selectFile = (file) => {
			selected = file;
			draft = file.content;
			checkedContent = file.content;
			dirty = false;
			if (anatomyPath) anatomyPath.textContent = file.path;
			if (anatomyBlurb) anatomyBlurb.textContent = file.blurb;
			if (textarea) textarea.value = file.content;
			syncOrigin();
			syncFileButtons();
			syncResetVisibility();
			renderPreview();
			renderReadout();
		};

		$$("[data-anatomy-file]").forEach((btn) => {
			btn.addEventListener("click", () => {
				const file = anatomyFiles.find(
					(f) => f.key === btn.dataset.anatomyFile,
				);
				if (file) selectFile(file);
			});
		});

		$$("[data-anatomy-group]").forEach((btn) => {
			btn.addEventListener("click", () => {
				const container = document.querySelector(
					`[data-anatomy-files="${btn.dataset.anatomyGroup}"]`,
				);
				if (!container) return;
				const open = container.hidden;
				container.hidden = !open;
				btn.setAttribute("aria-expanded", String(open));
				const svg = btn.querySelector("svg");
				if (svg) svg.style.transform = open ? "" : "rotate(-90deg)";
			});
		});

		viewRawBtn?.addEventListener("click", () => setViewMode("raw"));
		viewRenderedBtn?.addEventListener("click", () => setViewMode("rendered"));

		textarea?.addEventListener("input", () => {
			draft = textarea.value;
			dirty = true;
			syncResetVisibility();
			renderPreview();
			renderReadout();
		});

		validateBtn?.addEventListener("click", () => {
			checkedContent = draft;
			dirty = false;
			renderReadout();
		});

		resetBtn?.addEventListener("click", resetFile);

		readout?.addEventListener("click", (event) => {
			if (event.target.closest?.("[data-anatomy-discard]")) resetFile();
		});

		injectBtn?.addEventListener("click", () => {
			let next = draft
				.replace(/visibility:\s*"?[a-z]+\"?/, 'visibility: "confidential"')
				.replace(/lifecycle:\s*"?[a-z]+\"?/, 'lifecycle: "archived"');
			if (
				selected.visibility === "public" &&
				!next.includes('visibility: "confidential"')
			) {
				next = next.replace("visibility: public", 'visibility: "confidential"');
			}
			if (next === draft) {
				next = draft
					.replace(/^---\n/, "---\nextra_unknown: true\n")
					.replace(/title:.*/m, "title:");
			}
			draft = next;
			checkedContent = next;
			dirty = false;
			if (textarea) textarea.value = next;
			syncResetVisibility();
			setViewMode("raw");
			renderReadout();
		});

		// Initial sync (SSR already shows the default; this wires state).
		syncOrigin();
		syncResetVisibility();
	}

	/* ---------- Access: seat simulator ---------- */
	const accessCards = parseJsonBlock("access-data");
	const accessSeats = parseJsonBlock("access-seats-data");
	if (Array.isArray(accessCards) && Array.isArray(accessSeats)) {
		// Port of evaluateAccess from the design's AccessSection.tsx.
		const evaluateAccess = (seat, visibility, uncommitted) => {
			if (seat === "public-notes") {
				if (uncommitted) {
					return {
						visible: false,
						reason: "Uncommitted working file — not in Public Notes.",
					};
				}
				if (visibility === "public") {
					return { visible: true, reason: "Served publicly · read-only" };
				}
				return {
					visible: false,
					reason:
						visibility === "internal"
							? "Internal entry — not served by Public Notes."
							: "Private entry — never served by Public Notes.",
				};
			}
			if (seat === "git") {
				if (uncommitted) {
					return {
						visible: false,
						reason: "Not committed to Git yet — absent from HEAD.",
					};
				}
				return {
					visible: true,
					reason: "Git access reads every committed folder.",
				};
			}
			if (seat === "broker") {
				if (uncommitted) {
					return {
						visible: false,
						reason:
							"Broker uses committed snapshot. Commit + Refresh index first.",
					};
				}
				return {
					visible: true,
					reason: "Owner broker reads committed snapshot.",
				};
			}
			return {
				visible: true,
				reason: uncommitted
					? "In your working copy — local search sees it now."
					: "Visible in your local Vault Search session.",
			};
		};

		const SEAT_ICONS = {
			globe:
				'<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="h-4 w-4" aria-hidden="true"><circle cx="12" cy="12" r="10"></circle><path d="M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20"></path><path d="M2 12h20"></path></svg>',
			"git-branch":
				'<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="h-4 w-4" aria-hidden="true"><circle cx="6" cy="18" r="3"></circle><circle cx="6" cy="6" r="3"></circle><circle cx="18" cy="6" r="3"></circle><path d="M6 9v6"></path><path d="M18 9a9 9 0 0 1-9 9"></path></svg>',
			bot: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="h-4 w-4" aria-hidden="true"><path d="M12 8V4H8"></path><rect x="4" y="8" width="16" height="12" rx="2"></rect><path d="M2 14h2"></path><path d="M20 14h2"></path><path d="M15 13v2"></path><path d="M9 13v2"></path></svg>',
			monitor:
				'<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="h-4 w-4" aria-hidden="true"><rect x="2" y="3" width="20" height="18" rx="2"></rect><path d="M8 21h8"></path><path d="M12 18v3"></path></svg>',
		};

		const checkCircleTeal =
			'<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="h-3.5 w-3.5 shrink-0 text-brand-teal" aria-label="Readable"><path d="M21.801 10A10 10 0 1 1 17 3.335"></path><circle cx="12" cy="12" r="10"></circle><path d="m9 12 5 4 2-2"></path></svg>';

		let seat = "public-notes";
		let draftState = "none";

		const findSeat = (id) =>
			accessSeats.find((s) => s.id === id) || accessSeats[0];

		const slipHtml = (title, body, meta, access, draftBadge) => {
			if (!access.visible) {
				return `<div class="hatch-dim rounded-xl border border-paper/10 bg-paper/[0.03] p-3.5 text-paper/45 transition-all duration-300">
					<div class="flex items-center justify-between gap-2">
						<span class="truncate font-display text-[13.5px] font-medium text-paper/55">${escapeHtml(title)}</span>
						${ICONS.lock}
					</div>
					<p aria-label="Content not returned to this reader" class="mt-2 select-none font-mono text-[12px] tracking-[0.2em] text-paper/20">•••••••• •••• ••••••</p>
					<p class="mt-2.5 flex items-start gap-1.5 font-mono text-[10px] leading-snug text-brand-gold/70">${ICONS.eyeOff}<span>${escapeHtml(access.reason)}</span></p>
				</div>`;
			}
			const badge = draftBadge
				? draftBadge === "UNCOMMITTED"
					? `<span class="access-draft-badge-w shrink-0 rounded px-1.5 py-0.5 font-mono text-[8.5px] font-semibold">UNCOMMITTED</span>`
					: `<span class="shrink-0 rounded bg-brand-teal/15 px-1.5 py-0.5 font-mono text-[8.5px] font-semibold text-brand-teal">COMMITTED + INDEXED</span>`
				: checkCircleTeal;
			return `<div class="rounded-xl bg-cream p-3.5 text-ink shadow-[0_12px_26px_-14px_rgba(0,0,0,0.65)] ring-1 ring-brand-north/20 transition-all duration-300">
				<div class="flex items-start justify-between gap-2">
					<span class="font-display text-[14px] font-semibold leading-snug text-ink">${escapeHtml(title)}</span>
					${badge}
				</div>
				<p class="mt-2 text-[13px] leading-snug text-ink/85">${escapeHtml(body)}</p>
				<p class="mt-2.5 font-mono text-[9.5px] text-stone-ink">${escapeHtml(meta)}</p>
				<p class="mt-1.5 border-t border-ink/10 pt-1.5 font-mono text-[9.5px] text-brand-teal">✓ ${escapeHtml(access.reason)}</p>
			</div>`;
		};

		const renderRooms = () => {
			$$("[data-access-room]").forEach((container) => {
				const level = container.dataset.accessRoom;
				let html = accessCards
					.filter((c) => c.visibility === level)
					.map((c) =>
						slipHtml(
							c.title,
							c.body,
							c.meta,
							evaluateAccess(seat, c.visibility, false),
							null,
						),
					)
					.join("");
				if (level === "internal" && draftState !== "none") {
					const uncommitted = draftState === "working";
					html += slipHtml(
						"Cutover runbook (new edit)",
						"Draft steps added in your local editor. Mentions internal cutover window.",
						"visibility: internal",
						evaluateAccess(seat, "internal", uncommitted),
						uncommitted ? "UNCOMMITTED" : "COMMITTED + INDEXED",
					);
				}
				container.innerHTML = html;
			});
		};

		const renderSeatButtons = () => {
			$$("[data-access-seat]").forEach((btn) => {
				const s = findSeat(btn.dataset.accessSeat);
				const active = s.id === seat;
				btn.className = active
					? "flex items-start gap-3 rounded-2xl border border-cream bg-cream p-4 text-left text-ink shadow-[0_16px_34px_-18px_rgba(103,232,249,0.4)] transition-all"
					: "flex items-start gap-3 rounded-2xl border border-paper/12 bg-paper/[0.04] p-4 text-left text-paper transition-all hover:border-paper/30 hover:bg-paper/[0.08]";
				btn.setAttribute("aria-pressed", String(active));
				const wrap = active
					? s.id === "broker" || s.id === "git"
						? "mt-0.5 flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-brand-amber text-white"
						: "mt-0.5 flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-brand-teal text-white"
					: "mt-0.5 flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-paper/10 text-paper/85";
				const sub = active
					? "mt-1 block font-mono text-[10px] leading-snug text-stone-ink"
					: "mt-1 block font-mono text-[10px] leading-snug text-paper/55";
				btn.innerHTML = `<span class="${wrap}">${SEAT_ICONS[s.icon] || ""}</span>
					<span class="min-w-0">
						<span class="block font-display text-[15px] font-semibold leading-tight">${escapeHtml(s.label)}</span>
						<span class="${sub}">${escapeHtml(s.sub)}</span>
					</span>`;
			});
		};

		const DRAFT_DESCS = {
			none: "No extra draft exists yet. Click “Edit locally” to write an uncommitted Markdown file.",
			working:
				"Saved to disk in notes/internal/, not committed. Watch who can read it right now.",
			committed:
				"Committed to Git and broker index refreshed. Now watch it still skip Public Notes.",
		};

		const renderDraftBar = () => {
			const desc = document.getElementById("access-draft-desc");
			if (desc) desc.textContent = DRAFT_DESCS[draftState];
			const stateEl = document.getElementById("access-draft-state");
			if (stateEl) stateEl.textContent = draftState;
			const editBtn = document.getElementById("access-edit-btn");
			const commitBtn = document.getElementById("access-commit-btn");
			const resetBtn = document.getElementById("access-reset-btn");
			if (editBtn) {
				const base =
					"rounded-lg border border-paper/25 bg-paper/5 px-3.5 py-2 font-display text-[12.5px] font-semibold text-paper transition-colors hover:bg-paper/15";
				editBtn.className =
					draftState === "working" ? `${base} is-working` : base;
				editBtn.disabled = draftState === "working";
				editBtn.textContent =
					draftState === "working" ? "1 · In working copy" : "1. Edit locally";
			}
			if (commitBtn) {
				if (draftState === "working") {
					commitBtn.disabled = false;
					commitBtn.className =
						"rounded-lg border border-brand-north/35 px-3.5 py-2 font-display text-[12.5px] font-semibold text-brand-north transition-colors hover:bg-brand-north hover:text-deep";
				} else if (draftState === "committed") {
					commitBtn.disabled = true;
					commitBtn.className =
						"rounded-lg bg-brand-teal px-3.5 py-2 font-display text-[12.5px] font-semibold text-white transition-colors";
				} else {
					commitBtn.disabled = true;
					commitBtn.className =
						"cursor-not-allowed rounded-lg border border-brand-north/35 px-3.5 py-2 font-display text-[12.5px] font-semibold text-brand-north opacity-40 transition-colors";
				}
			}
			if (resetBtn) resetBtn.hidden = draftState === "none";
		};

		const VERDICT_ICONS = {
			warn: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="mt-0.5 h-5 w-5 shrink-0 text-brand-gold" aria-hidden="true"><path d="m10.29 3.86 8.2 14.14a2 2 0 0 1-1.72 3H7.23a2 2 0 0 1-1.72-3l8.2-14.14a2 2 0 0 1 3.58 0Z"></path><path d="M12 9v4"></path><path d="M12 17h.01"></path></svg>',
			eye: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="mt-0.5 h-5 w-5 shrink-0 text-brand-north" aria-hidden="true"><path d="M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 9.5-5.654 10.75 10.75 0 0 1 9.5 5.654 1 1 0 0 1 0 .696 10.75 10.75 0 0 1-9.5 5.654 10.75 10.75 0 0 1-9.5-5.654Z"></path><circle cx="12" cy="12" r="3"></circle></svg>',
			check:
				'<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="mt-0.5 h-5 w-5 shrink-0 text-brand-north" aria-hidden="true"><path d="M21.801 10A10 10 0 1 1 17 3.335"></path><circle cx="12" cy="12" r="10"></circle><path d="m9 12 5 4 2-2"></path></svg>',
			shield:
				'<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="h-3.5 w-3.5" aria-hidden="true"><path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"></path></svg>',
		};

		const renderVerdict = () => {
			const s = findSeat(seat);
			const verdict = document.getElementById("access-verdict");
			const iconSlot = document.getElementById("access-verdict-icon");
			const titleEl = verdict?.querySelector("p.font-display");
			const textEl = document.getElementById("access-verdict-text");
			const toolsEl = document.getElementById("access-verdict-tools");
			const actionEl = document.getElementById("access-verdict-action");
			if (!verdict) return;
			const warn = seat === "broker" || seat === "git";
			verdict.className = `mt-6 rounded-2xl border p-4 sm:p-5 ${warn ? "is-warn" : seat === "public-notes" ? "is-public" : "access-verdict-local"}`;
			if (iconSlot) {
				iconSlot.innerHTML = warn
					? VERDICT_ICONS.warn
					: seat === "public-notes"
						? VERDICT_ICONS.eye
						: VERDICT_ICONS.check;
			}
			if (titleEl) titleEl.textContent = `Viewing as: ${s.label}`;
			if (textEl) textEl.textContent = s.verdict;
			if (toolsEl) toolsEl.hidden = seat !== "broker";
			if (actionEl) {
				if (warn) {
					actionEl.innerHTML = `<button type="button" data-inspect="${seat === "broker" ? "L-21" : "query:repository"}" class="verdict-btn-gold inline-flex items-center gap-1.5 rounded-lg px-3.5 py-2 font-display text-[12px] font-semibold transition-opacity">${VERDICT_ICONS.shield} Check isolation evidence</button>`;
				} else {
					actionEl.innerHTML = `<button type="button" data-inspect="${seat === "public-notes" ? "L-15" : "L-03"}" class="inline-flex items-center gap-1.5 rounded-lg border border-paper/25 px-3.5 py-2 font-display text-[12px] font-medium text-paper hover:bg-paper/10">Ledger details</button>`;
				}
			}
		};

		const renderAccess = () => {
			renderSeatButtons();
			renderDraftBar();
			renderRooms();
			renderVerdict();
		};

		$$("[data-access-seat]").forEach((btn) => {
			btn.addEventListener("click", () => {
				seat = btn.dataset.accessSeat;
				renderAccess();
			});
		});
		document
			.getElementById("access-edit-btn")
			?.addEventListener("click", () => {
				if (draftState === "none") {
					draftState = "working";
					renderAccess();
				}
			});
		document
			.getElementById("access-commit-btn")
			?.addEventListener("click", () => {
				if (draftState === "working") {
					draftState = "committed";
					renderAccess();
				}
			});
		document
			.getElementById("access-reset-btn")
			?.addEventListener("click", () => {
				draftState = "none";
				renderAccess();
			});
	}

	/* ---------- Pipeline: steps, discard + rebuild ---------- */
	const pipelineSteps = parseJsonBlock("pipeline-data");
	if (Array.isArray(pipelineSteps) && pipelineSteps.length > 0) {
		let activeStep = 0;
		let discarded = false;
		let rebuilding = false;
		let rebuildTimers = [];

		const stepButtons = $$("[data-pipeline-step]");
		const panels = $$("[data-pipeline-panel]");
		const offlinePanel = document.getElementById("pipeline-offline");
		const detailPanel = document.getElementById("pipeline-detail");
		const srcChip = document.getElementById("pipeline-src-state");
		const discardBtn = document.getElementById("pipeline-discard-btn");
		const rebuildBtn = document.getElementById("pipeline-rebuild-btn");
		const rebuildBtn2 = document.getElementById("pipeline-rebuild-btn-2");
		const rebuildLabel2 = document.getElementById("pipeline-rebuild-label-2");
		const logBox = document.getElementById("pipeline-log");
		const logLines = document.getElementById("pipeline-log-lines");
		const progressBar = document.getElementById("pipeline-progress");

		const setButtonText = (btn, text) => {
			if (!btn) return;
			for (const node of btn.childNodes) {
				if (node.nodeType === Node.TEXT_NODE && node.textContent.trim()) {
					node.textContent = text;
					return;
				}
			}
			btn.textContent = text;
		};

		const applyPipelineState = () => {
			const current = pipelineSteps[activeStep];
			const currentDisabled = discarded && current.derived;
			panels.forEach((panel, index) => {
				const on = index === activeStep;
				panel.classList.toggle("hidden", !on);
				panel.classList.toggle("contents", on);
			});
			stepButtons.forEach((btn, index) => {
				const step = pipelineSteps[index];
				const ghost = discarded && step.derived;
				const selected = index === activeStep;
				btn.classList.toggle("is-selected", selected && !ghost);
				btn.classList.toggle("is-ghost", ghost);
				btn.setAttribute("aria-pressed", String(selected));
				const label = btn.querySelector("[data-pipeline-step-label]");
				if (label)
					label.textContent = ghost ? "Discarded · derived" : step.label;
			});
			if (offlinePanel) offlinePanel.hidden = !currentDisabled;
			if (detailPanel) detailPanel.hidden = currentDisabled;
			if (srcChip) {
				srcChip.textContent = discarded
					? "mirror/index absent"
					: "prepared mirror + read-only broker";
				srcChip.classList.toggle("is-gone", discarded);
			}
			if (discardBtn) discardBtn.hidden = discarded;
			if (rebuildBtn) rebuildBtn.hidden = !discarded;
		};

		const setRebuildingUi = (on) => {
			for (const btn of [rebuildBtn, rebuildBtn2]) {
				if (!btn) continue;
				btn.disabled = on;
				btn.classList.toggle("is-spinning", on);
			}
			setButtonText(
				rebuildBtn,
				on ? "Rebuilding from Git…" : "Rebuild from Git commit",
			);
			if (rebuildLabel2) {
				rebuildLabel2.textContent = on
					? "Rebuilding…"
					: "Rebuild mirror from Git";
			}
			if (discardBtn) discardBtn.disabled = on;
		};

		const runRebuild = () => {
			if (rebuilding) return;
			rebuilding = true;
			setRebuildingUi(true);
			if (logBox) logBox.hidden = false;
			if (logLines) logLines.innerHTML = "";
			if (progressBar) progressBar.style.width = "8%";
			const appendLine = (msg) => {
				if (!logLines) return;
				const p = document.createElement("p");
				p.textContent = `$ ${msg}`;
				logLines.append(p);
			};
			appendLine("Reading committed Git archive (notes/)…");
			const stages = [
				{
					at: 420,
					pct: 38,
					msg: "Exporting pristine source/ tree from pinned commit…",
				},
				{
					at: 860,
					pct: 68,
					msg: "Indexing writable mirror/ copy with Basic Memory…",
				},
				{
					at: 1320,
					pct: 92,
					msg: "Mounting separate read-only serving index…",
				},
				{
					at: 1750,
					pct: 100,
					msg: "Ready — read-only broker serving refreshed snapshot.",
				},
			];
			rebuildTimers = stages.map((stage) =>
				window.setTimeout(() => {
					if (progressBar) progressBar.style.width = `${stage.pct}%`;
					appendLine(stage.msg);
					if (stage.pct === 100) {
						rebuildTimers = [];
						rebuilding = false;
						setRebuildingUi(false);
						discarded = false;
						activeStep = 3;
						applyPipelineState();
					}
				}, stage.at),
			);
		};

		stepButtons.forEach((btn, index) => {
			btn.addEventListener("click", () => {
				if (rebuilding) return;
				activeStep = index;
				applyPipelineState();
			});
		});

		discardBtn?.addEventListener("click", () => {
			discarded = true;
			if (logLines) logLines.innerHTML = "";
			if (logBox) logBox.hidden = true;
			if (progressBar) progressBar.style.width = "8%";
			activeStep = 3;
			applyPipelineState();
		});

		rebuildBtn?.addEventListener("click", runRebuild);
		rebuildBtn2?.addEventListener("click", runRebuild);

		applyPipelineState();
	}

	/* ---------- Context types: memory, rules, skills ---------- */
	const contextData = parseJsonBlock("context-data");
	const contextMemory = parseJsonBlock("context-memory-data");
	if (contextData) {
		const globToRegExp = (glob) => {
			let out = "^";
			for (let i = 0; i < glob.length; i++) {
				const ch = glob[i];
				if (ch === "*") {
					if (glob[i + 1] === "*") {
						if (glob[i + 2] === "/") {
							out += "(?:.*/)?";
							i += 2;
						} else {
							out += ".*";
							i += 1;
						}
					} else {
						out += "[^/]*";
					}
				} else if (".+?^${}()|[]\\".includes(ch)) {
					out += `\\${ch}`;
				} else {
					out += ch;
				}
			}
			out += "$";
			return new RegExp(out);
		};

		const matchRules = (lang, path) =>
			contextData.rules.map((rule) => {
				const reasons = [];
				if (rule.languages) {
					if (!lang) reasons.push("language context missing");
					else if (!rule.languages.split(", ").includes(lang)) {
						reasons.push(`needs languages: ${rule.languages}`);
					}
				}
				if (rule.paths) {
					if (!path) reasons.push("path context missing");
					else if (!globToRegExp(rule.paths).test(path)) {
						reasons.push(`path outside ${rule.paths}`);
					}
				}
				return {
					rule,
					matches: reasons.length === 0,
					reason: reasons.join(" · "),
				};
			});

		// Rules card
		let ctxLang = "nix";
		let ctxPath = "API/nix/sub/flake.nix";
		const rulesList = document.getElementById("context-rules-list");
		const rulesCount = document.getElementById("context-rules-count");

		const ruleRowHtml = (outcome) => {
			const { rule, matches, reason } = outcome;
			const alwaysBadge = rule.always
				? '<span class="rounded bg-brand-teal/15 px-1 py-0.5 font-mono text-[8.5px] text-brand-teal">always</span>'
				: "";
			if (matches) {
				return `<div class="rounded-lg border border-brand-teal/30 bg-brand-teal/[0.07] px-2.5 py-2 text-left transition-opacity">
					<div class="flex items-center justify-between gap-2"><span class="font-mono text-[10px] font-semibold text-brand-teal">${escapeHtml(rule.file)}</span>${alwaysBadge}</div>
					<p class="mt-0.5 text-[11.5px] leading-snug text-ink/90">${escapeHtml(rule.summary)}</p>
				</div>`;
			}
			return `<div class="rounded-lg border border-transparent bg-ink/[0.03] px-2.5 py-2 text-left opacity-55 transition-opacity">
				<div class="flex items-center justify-between gap-2"><span class="font-mono text-[10px] font-semibold text-stone-ink">${escapeHtml(rule.file)}</span>${alwaysBadge}</div>
				<p class="mt-0.5 text-[11.5px] leading-snug text-ink/90">${escapeHtml(reason)}</p>
			</div>`;
		};

		const renderRules = () => {
			const outcomes = matchRules(ctxLang, ctxPath).sort(
				(a, b) => Number(b.matches) - Number(a.matches),
			);
			const matched = outcomes.filter((o) => o.matches).length;
			if (rulesCount) rulesCount.textContent = `${matched} / 6`;
			if (rulesList) rulesList.innerHTML = outcomes.map(ruleRowHtml).join("");
			$$("[data-context-lang]").forEach((btn) => {
				const active = (btn.dataset.contextLang || "") === ctxLang;
				btn.className = active
					? "rounded-md bg-brand-teal px-2 py-1 font-mono text-[10.5px] text-white transition-colors"
					: "rounded-md bg-paper px-2 py-1 font-mono text-[10.5px] text-stone-ink transition-colors hover:text-ink";
				btn.setAttribute("aria-pressed", String(active));
			});
			$$("[data-context-path]").forEach((btn) => {
				const active = (btn.dataset.contextPath || "") === ctxPath;
				btn.className = active
					? "rounded-md bg-ink px-2 py-1 font-mono text-[10px] text-paper transition-colors"
					: "rounded-md bg-paper px-2 py-1 font-mono text-[10px] text-stone-ink transition-colors hover:text-ink";
				btn.setAttribute("aria-pressed", String(active));
			});
		};

		$$("[data-context-lang]").forEach((btn) => {
			btn.addEventListener("click", () => {
				ctxLang = btn.dataset.contextLang || "";
				renderRules();
			});
		});
		$$("[data-context-path]").forEach((btn) => {
			btn.addEventListener("click", () => {
				ctxPath = btn.dataset.contextPath || "";
				renderRules();
			});
		});

		// Memory card
		if (Array.isArray(contextMemory)) {
			let memIdx = 2;
			const renderMemory = () => {
				const mem = contextMemory[memIdx];
				if (!mem) return;
				const def = document.getElementById("context-mem-definition");
				const folder = document.getElementById("context-mem-folder");
				const snippet = document.getElementById("context-mem-snippet");
				const idEl = document.getElementById("context-mem-id");
				if (def) def.textContent = mem.definition;
				if (folder) folder.textContent = `folder: ${mem.folder}`;
				if (snippet) snippet.textContent = `“${mem.snippet}”`;
				if (idEl) {
					idEl.textContent = `id: ${mem.realId}`;
					idEl.title = mem.realId;
				}
				$$("[data-context-memory]").forEach((btn) => {
					const active = Number(btn.dataset.contextMemory) === memIdx;
					btn.className = active
						? "rounded-lg bg-ink px-2 py-2 font-mono text-[11px] font-medium text-paper transition-colors"
						: "rounded-lg border border-ink/10 bg-cream px-2 py-2 font-mono text-[11px] font-medium text-stone-ink transition-colors hover:text-ink";
					btn.setAttribute("aria-pressed", String(active));
				});
			};
			$$("[data-context-memory]").forEach((btn) => {
				btn.addEventListener("click", () => {
					memIdx = Number(btn.dataset.contextMemory);
					renderMemory();
				});
			});
		}

		// Skills card
		const skills = contextData.skills || [];
		let skillIdx = 0;
		let skillAction = "idle";
		const skillPathEl = document.getElementById("context-skill-path");
		const skillDescEl = document.getElementById("context-skill-description");
		const skillLinesEl = document.getElementById("context-skill-lines");
		const skillGhEl = document.getElementById("context-skill-gh");
		const skillIdleEl = document.getElementById("context-skill-idle");
		const skillSourceEl = document.getElementById("context-skill-source");
		const skillSecretsEl = document.getElementById("context-skill-secrets");
		const skillReadBtn = document.getElementById("context-skill-read-btn");
		const skillSecretsBtn = document.getElementById(
			"context-skill-secrets-btn",
		);

		const renderSkill = () => {
			const skill = skills[skillIdx];
			if (!skill) return;
			if (skillPathEl) skillPathEl.textContent = skill.path;
			if (skillDescEl) skillDescEl.textContent = skill.description;
			if (skillLinesEl) {
				skillLinesEl.innerHTML = skill.lines
					.map(
						(line) =>
							`<li class="flex gap-1.5"><span class="text-brand-teal">·</span><span>${escapeHtml(line)}</span></li>`,
					)
					.join("");
			}
			if (skillGhEl) skillGhEl.href = skill.gh;
			if (skillIdleEl) skillIdleEl.hidden = skillAction !== "idle";
			if (skillSourceEl) skillSourceEl.hidden = skillAction !== "source";
			if (skillSecretsEl) skillSecretsEl.hidden = skillAction !== "secrets";
			$$("[data-context-skill]").forEach((btn) => {
				const active = btn.dataset.contextSkill === skill.id;
				btn.className = active
					? "rounded-xl bg-ink px-3 py-2.5 text-left font-mono text-[11.5px] font-semibold text-paper transition-colors"
					: "rounded-xl border border-ink/12 bg-cream px-3 py-2.5 text-left font-mono text-[11.5px] font-semibold text-ink transition-colors hover:bg-sand";
				btn.setAttribute("aria-pressed", String(active));
				const sub = btn.querySelector("span");
				if (sub) {
					sub.className = active
						? "mt-0.5 block font-mono text-[9.5px] font-normal text-brand-north"
						: "mt-0.5 block font-mono text-[9.5px] font-normal text-muted-ink";
				}
			});
			if (skillReadBtn) {
				skillReadBtn.className =
					skillAction === "source"
						? "inline-flex items-center justify-center gap-1.5 rounded-xl bg-brand-teal px-3 py-2.5 font-display text-[12px] font-semibold text-white transition-colors"
						: "inline-flex items-center justify-center gap-1.5 rounded-xl bg-deep px-3 py-2.5 font-display text-[12px] font-semibold text-paper transition-colors hover:bg-brand-teal";
				skillReadBtn.setAttribute(
					"aria-pressed",
					String(skillAction === "source"),
				);
			}
			if (skillSecretsBtn) {
				skillSecretsBtn.className =
					skillAction === "secrets"
						? "inline-flex items-center justify-center gap-1.5 rounded-xl border border-brand-amber bg-brand-amber px-3 py-2.5 font-display text-[12px] font-semibold text-white transition-colors"
						: "inline-flex items-center justify-center gap-1.5 rounded-xl border border-ink/20 bg-cream px-3 py-2.5 font-display text-[12px] font-semibold text-ink transition-colors hover:border-brand-amber hover:text-brand-amber";
				skillSecretsBtn.setAttribute(
					"aria-pressed",
					String(skillAction === "secrets"),
				);
			}
		};

		$$("[data-context-skill]").forEach((btn) => {
			btn.addEventListener("click", () => {
				const idx = skills.findIndex((s) => s.id === btn.dataset.contextSkill);
				if (idx >= 0) {
					skillIdx = idx;
					skillAction = "idle";
					renderSkill();
				}
			});
		});
		skillReadBtn?.addEventListener("click", () => {
			skillAction = "source";
			renderSkill();
		});
		skillSecretsBtn?.addEventListener("click", () => {
			skillAction = "secrets";
			renderSkill();
		});
	}

	/* ---------- Ledger: filters, rows, focus ---------- */
	var applyLedgerFocus = () => {};
	const ledgerItems = parseJsonBlock("ledger-data");
	if (Array.isArray(ledgerItems) && ledgerItems.length > 0) {
		const BUCKET_LABELS = {
			working: "Working today",
			fixture: "Synthetic / fixture-tested",
			notshipped: "Next, open & not shipped",
		};
		const LANE_LINES = {
			working: "Line 01",
			fixture: "Line 02",
			notshipped: "Line 03",
		};
		const FILTERED_LABEL = "Filtered · click to clear";

		let ledgerBucket = "all";
		let ledgerCategory = "all";
		let ledgerQuery = "";
		const expandedRefs = new Set();
		let highlightTimer = null;
		let highlightedEl = null;

		const searchInput = document.getElementById("ledger-search");
		const shownCountEl = document.getElementById("ledger-shown-count");
		const expandBtn = document.getElementById("ledger-expand-btn");
		const resetBtnL = document.getElementById("ledger-reset-btn");
		const emptyEl = document.getElementById("ledger-empty");

		const rowFor = (ref) =>
			document.querySelector(`[data-ledger-ref="${ref}"]`);

		const itemMatches = (item) => {
			if (ledgerBucket !== "all" && item.bucket !== ledgerBucket) return false;
			if (ledgerCategory !== "all" && item.category !== ledgerCategory)
				return false;
			const q = ledgerQuery.trim().toLowerCase();
			if (!q) return true;
			const hay = [
				item.ref,
				item.title,
				item.summary,
				item.boundary,
				item.sublabel,
				BUCKET_LABELS[item.bucket] || "",
				...item.keywords,
			]
				.join(" ")
				.toLowerCase();
			return q.split(/\s+/).every((token) => hay.includes(token));
		};

		const syncRow = (ref) => {
			const row = rowFor(ref);
			if (!row) return;
			const open = expandedRefs.has(ref);
			const sources = row.querySelector(`[data-ledger-sources="${ref}"]`);
			const toggle = row.querySelector(`[data-ledger-toggle="${ref}"]`);
			const label = row.querySelector("[data-ledger-toggle-label]");
			const item = ledgerItems.find((i) => i.ref === ref);
			if (sources) sources.classList.toggle("open", open);
			if (toggle) {
				toggle.setAttribute("aria-expanded", String(open));
				const svg = toggle.querySelector("svg");
				if (svg) svg.style.transform = open ? "rotate(180deg)" : "";
			}
			if (label && item) {
				label.textContent = open
					? "Hide sources"
					: `Sources (${item.sources.length})`;
			}
		};

		const applyFilters = () => {
			let shown = 0;
			const visibleRefs = [];
			for (const item of ledgerItems) {
				const row = rowFor(item.ref);
				const match = itemMatches(item);
				if (row) row.hidden = !match;
				if (match) {
					shown += 1;
					visibleRefs.push(item.ref);
				}
			}
			if (shownCountEl) shownCountEl.textContent = String(shown);
			if (emptyEl) emptyEl.hidden = shown !== 0;
			const hasFilters =
				ledgerBucket !== "all" ||
				ledgerCategory !== "all" ||
				ledgerQuery.trim() !== "";
			if (resetBtnL) resetBtnL.hidden = !hasFilters;
			if (expandBtn) {
				expandBtn.hidden = shown === 0;
				const allOpen =
					visibleRefs.length > 0 &&
					visibleRefs.every((r) => expandedRefs.has(r));
				expandBtn.textContent = allOpen ? "Collapse links" : "Expand links";
			}
			// Chips
			$$("button[data-ledger-bucket]").forEach((btn) => {
				const active = btn.dataset.ledgerBucket === ledgerBucket;
				btn.className = active
					? "rounded-lg bg-ink px-3 py-1.5 font-display text-[12px] font-semibold text-paper transition-colors"
					: "rounded-lg px-3 py-1.5 font-display text-[12px] font-semibold text-stone-ink transition-colors hover:text-ink";
				btn.setAttribute("aria-pressed", String(active));
			});
			$$("button[data-ledger-category]").forEach((btn) => {
				const active = btn.dataset.ledgerCategory === ledgerCategory;
				btn.className = active
					? "rounded-full bg-brand-teal px-3 py-1.5 font-display text-[12px] font-medium text-white transition-colors"
					: "rounded-full bg-ink/[0.04] px-3 py-1.5 font-display text-[12px] font-medium text-stone-ink transition-colors hover:bg-ink/10 hover:text-ink";
				btn.setAttribute("aria-pressed", String(active));
			});
			// Lanes
			$$("[data-ledger-lane]").forEach((btn) => {
				const laneBucket = btn.dataset.ledgerLane;
				const active = ledgerBucket === laneBucket;
				btn.classList.toggle("is-active", active);
				btn.setAttribute("aria-pressed", String(active));
				const badgeText = btn.querySelector("[data-ledger-lane-badge]");
				if (badgeText) {
					badgeText.textContent = active
						? FILTERED_LABEL
						: LANE_LINES[laneBucket];
					const badge = badgeText.closest("span");
					if (badge) badge.classList.toggle("opacity-80", !active);
				}
			});
		};

		const resetLedger = () => {
			ledgerBucket = "all";
			ledgerCategory = "all";
			ledgerQuery = "";
			if (searchInput) searchInput.value = "";
			applyFilters();
		};

		applyLedgerFocus = (focus) => {
			ledgerBucket = focus.bucket || "all";
			ledgerCategory = focus.category || "all";
			ledgerQuery = focus.query || "";
			if (searchInput) searchInput.value = ledgerQuery;
			window.clearTimeout(highlightTimer);
			if (highlightedEl) {
				highlightedEl.classList.remove("ledger-highlight");
				highlightedEl = null;
			}
			if (focus.ref) {
				expandedRefs.add(focus.ref);
				syncRow(focus.ref);
				const row = rowFor(focus.ref);
				if (row) {
					row.classList.add("ledger-highlight");
					highlightedEl = row;
					highlightTimer = window.setTimeout(() => {
						row.classList.remove("ledger-highlight");
						if (highlightedEl === row) highlightedEl = null;
					}, 6500);
				}
			}
			applyFilters();
			// Re-apply highlight after filtering (row may have been hidden/shown).
			if (focus.ref) syncRow(focus.ref);
		};

		searchInput?.addEventListener("input", () => {
			ledgerQuery = searchInput.value;
			applyFilters();
		});

		$$("button[data-ledger-bucket]").forEach((btn) => {
			btn.addEventListener("click", () => {
				ledgerBucket = btn.dataset.ledgerBucket;
				applyFilters();
			});
		});
		$$("button[data-ledger-category]").forEach((btn) => {
			btn.addEventListener("click", () => {
				ledgerCategory = btn.dataset.ledgerCategory;
				applyFilters();
			});
		});
		$$("[data-ledger-lane]").forEach((btn) => {
			btn.addEventListener("click", () => {
				const laneBucket = btn.dataset.ledgerLane;
				ledgerBucket = ledgerBucket === laneBucket ? "all" : laneBucket;
				ledgerCategory = "all";
				ledgerQuery = "";
				if (searchInput) searchInput.value = "";
				applyFilters();
			});
		});

		$$("[data-ledger-toggle]").forEach((btn) => {
			btn.addEventListener("click", () => {
				const ref = btn.dataset.ledgerToggle;
				if (expandedRefs.has(ref)) expandedRefs.delete(ref);
				else expandedRefs.add(ref);
				syncRow(ref);
				applyFilters();
			});
		});

		expandBtn?.addEventListener("click", () => {
			const visible = ledgerItems.filter(itemMatches).map((i) => i.ref);
			const allOpen =
				visible.length > 0 && visible.every((r) => expandedRefs.has(r));
			if (allOpen) {
				for (const ref of visible) expandedRefs.delete(ref);
			} else {
				for (const ref of visible) expandedRefs.add(ref);
			}
			for (const ref of visible) syncRow(ref);
			applyFilters();
		});

		resetBtnL?.addEventListener("click", resetLedger);
		document
			.getElementById("ledger-empty-reset")
			?.addEventListener("click", resetLedger);
		document
			.getElementById("ledger-show-all")
			?.addEventListener("click", resetLedger);

		applyFilters();
	}

	/* ---------- QuickStart: tabs + copy ---------- */
	const quickTabs = parseJsonBlock("quickstart-data");
	if (Array.isArray(quickTabs) && quickTabs.length > 0) {
		const linesEl = document.getElementById("quickstart-lines");
		const noteEl = document.getElementById("quickstart-note");
		const copyBtn = document.getElementById("quickstart-copy-btn");
		let activeTabId = "direnv";
		let copyTimer = null;

		const resetCopyUi = () => {
			if (!copyBtn) return;
			const copyIcon = $(".copy-icon", copyBtn);
			const checkIcon = $(".check-icon", copyBtn);
			const label = $(".copy-label", copyBtn);
			if (copyIcon) copyIcon.hidden = false;
			if (checkIcon) checkIcon.hidden = true;
			if (label && copyBtn.dataset.labelCopy)
				label.textContent = copyBtn.dataset.labelCopy;
			copyBtn.classList.remove("is-copied");
		};

		const renderTab = () => {
			const tab = quickTabs.find((t) => t.id === activeTabId) || quickTabs[0];
			if (linesEl) {
				linesEl.innerHTML = tab.lines
					.map((line) => {
						const glyph = line.comment ? "#" : "$";
						const text = line.comment
							? line.text.replace(/^#\s?/, "")
							: line.text;
						const cls = line.comment
							? "whitespace-nowrap text-paper/45"
							: "whitespace-nowrap text-paper";
						return `<div class="flex items-start gap-3 overflow-x-auto"><span class="select-none text-brand-north/60">${glyph}</span><span class="${cls}">${escapeHtml(text)}</span></div>`;
					})
					.join("");
			}
			if (noteEl) {
				noteEl.textContent = tab.note;
				noteEl.classList.toggle("is-warning", Boolean(tab.warning));
			}
			if (copyBtn) {
				copyBtn.dataset.copy = tab.copyValue;
				resetCopyUi();
			}
			$$("[data-quickstart-tab]").forEach((btn) => {
				const active = btn.dataset.quickstartTab === tab.id;
				const tabObj = quickTabs.find(
					(t) => t.id === btn.dataset.quickstartTab,
				);
				if (active && tabObj?.warning) {
					btn.className =
						"quickstart-tab-gold rounded-lg px-3 py-2 font-display text-[12px] font-semibold transition-colors";
				} else if (active) {
					btn.className =
						"rounded-lg bg-paper px-3 py-2 font-display text-[12px] font-semibold text-deep transition-colors";
				} else {
					btn.className =
						"rounded-lg px-3 py-2 font-display text-[12px] font-semibold text-paper/65 transition-colors hover:bg-paper/[0.07] hover:text-paper";
				}
				btn.setAttribute("aria-selected", String(active));
			});
			window.clearTimeout(copyTimer);
		};

		$$("[data-quickstart-tab]").forEach((btn) => {
			btn.addEventListener("click", () => {
				activeTabId = btn.dataset.quickstartTab;
				renderTab();
			});
		});

		copyBtn?.addEventListener("click", async () => {
			try {
				await copyText(copyBtn.dataset.copy || "");
			} catch {
				return;
			}
			const copyIcon = $(".copy-icon", copyBtn);
			const checkIcon = $(".check-icon", copyBtn);
			const label = $(".copy-label", copyBtn);
			if (copyIcon) copyIcon.hidden = true;
			if (checkIcon) checkIcon.hidden = false;
			if (label && copyBtn.dataset.labelCopied) {
				label.textContent = copyBtn.dataset.labelCopied;
			}
			copyBtn.classList.add("is-copied");
			window.clearTimeout(copyTimer);
			copyTimer = window.setTimeout(resetCopyUi, 2200);
		});
	}
})();
