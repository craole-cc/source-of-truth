document.querySelectorAll(".site-menu").forEach((menu) => {
	const summary = menu.querySelector("summary");

	menu.addEventListener("toggle", () => {
		summary.setAttribute("aria-expanded", String(menu.open));
	});

	menu.querySelectorAll("a").forEach((link) => {
		link.addEventListener("click", () => {
			menu.open = false;
			summary.focus();
		});
	});

	document.addEventListener("focusin", (event) => {
		if (menu.open && !menu.contains(event.target)) {
			menu.open = false;
			summary.focus();
		}
	});

	document.addEventListener("keydown", (event) => {
		if (event.key === "Escape" && menu.open) {
			menu.open = false;
			summary.focus();
		}
	});
});
