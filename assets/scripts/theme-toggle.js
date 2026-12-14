(() => {
	const STORAGE_KEY = "sot-theme";
	const root = document.documentElement;

	const readStoredTheme = () => {
		try {
			return window.localStorage.getItem(STORAGE_KEY);
		} catch {
			return null;
		}
	};

	const writeStoredTheme = (theme) => {
		try {
			window.localStorage.setItem(STORAGE_KEY, theme);
		} catch {
			// Storage can be unavailable in private browsing; the switch still works for the session.
		}
	};

	const currentTheme = () =>
		root.dataset.theme === "dark" || root.dataset.theme === "light"
			? root.dataset.theme
			: null;

	const systemTheme = () =>
		window.matchMedia("(prefers-color-scheme: dark)").matches
			? "dark"
			: "light";

	// Effective theme: an explicit data-theme choice, else the system preference.
	const effectiveTheme = () => currentTheme() ?? systemTheme();

	const setRootTheme = (theme) => {
		if (theme === "dark" || theme === "light") root.dataset.theme = theme;
		else root.removeAttribute("data-theme");
	};

	// Runs from <head> before first paint: apply a stored choice immediately.
	const stored = readStoredTheme();
	if (stored === "dark" || stored === "light") setRootTheme(stored);

	const syncBrandLogos = (theme) => {
		document
			.querySelectorAll('picture source[media*="prefers-color-scheme"]')
			.forEach((source) => {
				if (theme === "dark") source.setAttribute("media", "all");
				else if (theme === "light") source.setAttribute("media", "not all");
				else source.setAttribute("media", "(prefers-color-scheme: dark)");
			});
	};

	const syncToggleButtons = (theme) => {
		document.querySelectorAll(".theme-toggle").forEach((button) => {
			const label =
				theme === "dark" ? button.dataset.labelLight : button.dataset.labelDark;
			if (!label) return;
			button.setAttribute("aria-label", label);
			button.setAttribute("title", label);
		});
	};

	const syncDocument = () => {
		// Brand logos follow the system unless the user pinned a choice.
		syncBrandLogos(effectiveTheme());
		syncToggleButtons(effectiveTheme());
	};

	document.addEventListener("DOMContentLoaded", () => {
		syncDocument();
		document.querySelectorAll(".theme-toggle").forEach((button) => {
			button.addEventListener("click", () => {
				const next = effectiveTheme() === "dark" ? "light" : "dark";
				setRootTheme(next);
				writeStoredTheme(next);
				syncDocument();
			});
		});
	});
})();
