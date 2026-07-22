(function (window) {
  async function request(path, options) {
    const response = await fetch(path, Object.assign({
      headers: { "Accept": "application/json" }
    }, options || {}));
    const text = await response.text();
    let payload = {};
    try {
      payload = text ? JSON.parse(text) : {};
    } catch (error) {
      payload = { ok: false, error: "bad_json", message: text };
    }
    if (!response.ok || payload.ok === false) {
      const message = payload.message || payload.error || response.statusText;
      const err = new Error(message);
      err.status = response.status;
      err.payload = payload;
      throw err;
    }
    return payload.data;
  }

  function token() {
    return sessionStorage.getItem("otc_admin_token") || "";
  }

  function setToken(value) {
    sessionStorage.setItem("otc_admin_token", value);
  }

  function adminHeaders(extra) {
    return Object.assign({
      "Accept": "application/json",
      "Content-Type": "application/json",
      "Authorization": "Bearer " + token()
    }, extra || {});
  }

  window.OtcApi = {
    request,
    token,
    setToken,
    publicServer: () => request("/api/public/server"),
    publicPlayers: () => request("/api/public/players"),
    publicMap: () => request("/api/public/map"),
    publicMetrics: () => request("/api/public/metrics"),
    login: (password) => request("/api/admin/login", {
      method: "POST",
      headers: { "Content-Type": "application/json", "Accept": "application/json" },
      body: JSON.stringify({ password })
    }),
    adminOverview: () => request("/api/admin/overview", { headers: adminHeaders() }),
    adminEvents: () => request("/api/admin/events", { headers: adminHeaders() }),
    rcon: (command) => request("/api/admin/rcon", {
      method: "POST",
      headers: adminHeaders(),
      body: JSON.stringify({ command })
    }),
    save: () => request("/api/admin/save", { method: "POST", headers: adminHeaders() }),
    action: (path) => request(path, { method: "POST", headers: adminHeaders() })
  };
})(window);
