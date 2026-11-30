const panel = document.getElementById("vault-index-status");

async function updateIndexStatus() {
	try {
		const response = await fetch(panel.dataset.statusUrl);
		if (response.status === 200) {
			panel.innerHTML = await response.text();
			return;
		}
		if (response.status !== 204) return;
	} catch {
		// The app may be restarting in the development watcher.
	}
	window.setTimeout(updateIndexStatus, 2000);
}

if (panel?.dataset.statusUrl) window.setTimeout(updateIndexStatus, 2000);
