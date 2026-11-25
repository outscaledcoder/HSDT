// Points the download and GitHub links at this site's repository, worked out from its
// GitHub Pages address (owner.github.io/repo), and shows the latest release's version.
// The repository can also be set on <html data-repo="owner/repo"> (for a custom domain).
(function () {
  var repo = document.documentElement.getAttribute("data-repo") || "";
  var host = location.hostname.match(/^([^.]+)\.github\.io$/i);
  if (host) {
    var first = location.pathname.split("/").filter(Boolean)[0];
    repo = host[1] + "/" + (first || host[1] + ".github.io");
  }
  if (!/^[\w.-]+\/[\w.-]+$/.test(repo)) return; // a local preview: links stay on the page

  var base = "https://github.com/" + repo;
  document.querySelectorAll("[data-download]").forEach(function (a) {
    a.href = base + "/releases/latest/download/hs-tracker.exe";
  });
  document.querySelectorAll("[data-github]").forEach(function (a) {
    a.href = base;
  });

  fetch("https://api.github.com/repos/" + repo + "/releases/latest")
    .then(function (r) { return r.ok ? r.json() : null; })
    .then(function (release) {
      if (!release) return;
      var parts = [release.tag_name];
      if (release.published_at) {
        parts.push(new Date(release.published_at).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" }));
      }
      var exe = (release.assets || []).filter(function (a) { return /\.exe$/i.test(a.name); })[0];
      if (exe) parts.push((exe.size / 1048576).toFixed(1) + " MB");
      document.querySelectorAll("[data-version]").forEach(function (el) {
        el.textContent = parts.join(" · ");
      });
    })
    .catch(function () {});
})();
