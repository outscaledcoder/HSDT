// Points the download and GitHub links at this site's repository, set on
// <html data-repo="owner/repo"> (or worked out from a GitHub Pages address,
// owner.github.io/repo), and shows the latest release's version.
(function () {
  var repo = document.documentElement.getAttribute("data-repo") || "";
  var host = location.hostname.match(/^([^.]+)\.github\.io$/i);
  if (host) {
    var first = location.pathname.split("/").filter(Boolean)[0];
    repo = host[1] + "/" + (first || host[1] + ".github.io");
  }
  if (!/^[\w.-]+\/[\w.-]+$/.test(repo)) return; // a local preview: links stay on the page

  var base = "https://github.com/" + repo;
  // The releases page until GitHub confirms the latest release has the .exe: a direct
  // link to a file that isn't there yet (a release still building) is a 404 page.
  var setDownload = function (href) {
    document.querySelectorAll("[data-download]").forEach(function (a) {
      a.href = href;
    });
  };
  setDownload(base + "/releases/latest");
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
      if (exe) {
        parts.push((exe.size / 1048576).toFixed(1) + " MB");
        setDownload(exe.browser_download_url);
      }
      document.querySelectorAll("[data-version]").forEach(function (el) {
        el.textContent = parts.join(" · ");
      });
    })
    .catch(function () {});
})();
