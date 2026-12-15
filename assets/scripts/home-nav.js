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
