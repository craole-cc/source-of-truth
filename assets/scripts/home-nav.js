(() => {
	document.documentElement.classList.add("js");

	const openButton = document.getElementById("menuOpenBtn");
	const closeButton = document.getElementById("menuCloseBtn");
	const drawer = document.getElementById("mobileDrawer");
	const desktopLayout = window.matchMedia("(min-width: 900px)");

	if (openButton && closeButton && drawer) {
		let previousBodyOverflow = "";

		const focusableElements = () =>
			Array.from(
				drawer.querySelectorAll(
					'a[href], button:not([disabled]), [tabindex]:not([tabindex="-1"])',
				),
			).filter((element) => !element.hasAttribute("hidden"));

		const setDrawerOpen = (open, restoreFocus = false) => {
			drawer.classList.toggle("is-open", open);
			drawer.setAttribute("aria-hidden", String(!open));
			drawer.inert = !open;
			openButton.setAttribute("aria-expanded", String(open));

			if (open) {
				drawer.setAttribute("role", "dialog");
				drawer.setAttribute("aria-modal", "true");
				previousBodyOverflow = document.body.style.overflow;
				document.body.style.overflow = "hidden";
				closeButton.focus();
			} else {
				drawer.removeAttribute("role");
				drawer.removeAttribute("aria-modal");
				document.body.style.overflow = previousBodyOverflow;
				if (restoreFocus) openButton.focus();
			}
		};

		openButton.addEventListener("click", () => setDrawerOpen(true));
		closeButton.addEventListener("click", () => setDrawerOpen(false, true));

		drawer.querySelectorAll("a[href]").forEach((link) => {
			link.addEventListener("click", () => {
				setDrawerOpen(false);
				if (!link.hash) return;

				const target = document.getElementById(
					decodeURIComponent(link.hash.slice(1)),
				);
				if (!target) return;

				window.setTimeout(() => {
					const previousTabIndex = target.getAttribute("tabindex");
					if (previousTabIndex === null) target.setAttribute("tabindex", "-1");
					target.focus({ preventScroll: true });
					if (previousTabIndex === null) {
						target.addEventListener(
							"blur",
							() => target.removeAttribute("tabindex"),
							{ once: true },
						);
					}
				}, 0);
			});
		});

		drawer.addEventListener("click", (event) => {
			if (event.target === drawer) setDrawerOpen(false, true);
		});

		document.addEventListener("keydown", (event) => {
			if (!drawer.classList.contains("is-open")) return;

			if (event.key === "Escape") {
				event.preventDefault();
				setDrawerOpen(false, true);
				return;
			}

			if (event.key !== "Tab") return;
			const items = focusableElements();
			if (items.length === 0) {
				event.preventDefault();
				closeButton.focus();
				return;
			}

			const first = items[0];
			const last = items[items.length - 1];
			if (event.shiftKey && document.activeElement === first) {
				event.preventDefault();
				last.focus();
			} else if (!event.shiftKey && document.activeElement === last) {
				event.preventDefault();
				first.focus();
			}
		});

		const syncDrawerToViewport = () => {
			if (desktopLayout.matches && drawer.classList.contains("is-open")) {
				setDrawerOpen(false);
			}
		};
		desktopLayout.addEventListener("change", syncDrawerToViewport);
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
