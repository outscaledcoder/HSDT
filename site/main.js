(function () {
  "use strict";

  var calm = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  var finePointer = window.matchMedia("(pointer: fine)").matches;
  var $ = function (sel, root) { return (root || document).querySelector(sel); };
  var $$ = function (sel, root) { return Array.prototype.slice.call((root || document).querySelectorAll(sel)); };
  var easeOut = function (t) { return 1 - Math.pow(1 - t, 3); };

  // ---- Download and GitHub links ----
  // Point at the repository on <html data-repo="owner/repo"> (or worked out from a
  // GitHub Pages address, owner.github.io/repo), and show the latest release.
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
      $$("[data-download]").forEach(function (a) { a.href = href; });
    };
    setDownload(base + "/releases/latest");
    $$("[data-github]").forEach(function (a) { a.href = base; });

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
        $$("[data-version]").forEach(function (el) { el.textContent = parts.join(" · "); });
      })
      .catch(function () {});
  })();

  // Counts a number up from `from` to `to`, writing it with `format`.
  function tween(from, to, ms, step, done) {
    if (calm) { step(to); if (done) done(); return; }
    var start = performance.now(), over = false;
    var finish = function () {
      if (over) return;
      over = true;
      step(to);
      if (done) done();
    };
    // A frame's time can be a little before `start`; and frames stop in a hidden
    // tab, so the end value is set on a timer too.
    setTimeout(finish, ms + 120);
    (function frame(now) {
      if (over) return;
      var t = Math.max(0, Math.min(1, (now - start) / ms));
      if (t >= 1) { finish(); return; }
      step(from + (to - from) * easeOut(t));
      requestAnimationFrame(frame);
    })(start);
  }

  // Runs `fn` once, the first time `el` comes into view.
  function onceVisible(el, fn, margin) {
    if (!("IntersectionObserver" in window)) { fn(); return; }
    var io = new IntersectionObserver(function (entries) {
      entries.forEach(function (e) {
        if (e.isIntersecting) { io.disconnect(); fn(); }
      });
    }, { rootMargin: margin || "0px 0px -12% 0px" });
    io.observe(el);
  }

  // ---- The headline, word by word ----
  $$("h1[data-split]").forEach(function (h) {
    var words = h.textContent.trim().split(/\s+/);
    h.textContent = "";
    h.setAttribute("aria-label", words.join(" "));
    words.forEach(function (w, i) {
      var s = document.createElement("span");
      s.className = "w";
      s.setAttribute("aria-hidden", "true");
      s.textContent = w;
      s.style.transitionDelay = 120 + i * 70 + "ms";
      h.appendChild(s);
      if (i < words.length - 1) h.appendChild(document.createTextNode(" "));
    });
  });

  // ---- Coming into view, one after another ----
  var reveals = $$(".reveal");
  reveals.forEach(function (el) {
    var sibs = Array.prototype.filter.call(el.parentNode.children, function (c) { return c.classList.contains("reveal"); });
    var i = sibs.indexOf(el);
    var delay = Math.min(i, 6) * 85;
    if (delay) el.style.transitionDelay = delay + "ms";
    onceVisible(el, function () {
      el.classList.add("in");
      if (el.hasAttribute("data-split")) return;
      // Once in, hand the element back to its own hover transitions.
      setTimeout(function () {
        el.classList.remove("reveal", "in");
        el.style.transitionDelay = "";
      }, delay + 1000);
    });
  });

  // ---- Numbers that count up ----
  $$("[data-count]").forEach(function (b) {
    var to = +b.getAttribute("data-count");
    if (!calm) b.textContent = "0";
    onceVisible(b, function () {
      tween(0, to, 1500, function (v) { b.textContent = Math.round(v); });
    });
  });

  // ---- Counters popping in ----
  $$("[data-pills]").forEach(function (ul) {
    var items = $$("li", ul);
    items.forEach(function (li, i) { li.style.transitionDelay = 200 + i * 70 + "ms"; });
    var nums = $$("b[data-to]", ul);
    if (!calm) nums.forEach(function (b) { b.textContent = "0"; });
    onceVisible(ul, function () {
      ul.classList.add("in");
      nums.forEach(function (b, i) {
        setTimeout(function () {
          tween(0, +b.getAttribute("data-to"), 1100, function (v) { b.textContent = Math.round(v); });
        }, 400 + i * 70);
      });
    });
  });

  // ---- A light under the cursor on the tiles ----
  if (finePointer) {
    $$("[data-spot]").forEach(function (tile) {
      tile.addEventListener("pointermove", function (e) {
        var r = tile.getBoundingClientRect();
        tile.style.setProperty("--mx", e.clientX - r.left + "px");
        tile.style.setProperty("--my", e.clientY - r.top + "px");
      });
    });
  }

  // ---- The window in the hero leans toward the cursor ----
  var tilt = $("[data-tilt]");
  var tiltImg = tilt && $(".window", tilt);
  if (tilt && tiltImg && finePointer && !calm) {
    var pending = null;
    tilt.addEventListener("pointermove", function (e) {
      var r = tilt.getBoundingClientRect();
      var x = (e.clientX - r.left) / r.width - 0.5;
      var y = (e.clientY - r.top) / r.height - 0.5;
      if (pending) return;
      pending = requestAnimationFrame(function () {
        pending = null;
        tiltImg.style.setProperty("--ry", (-9 + x * 10).toFixed(2) + "deg");
        tiltImg.style.setProperty("--rx", (4 - y * 7).toFixed(2) + "deg");
      });
    });
    tilt.addEventListener("pointerleave", function () {
      tiltImg.style.removeProperty("--ry");
      tiltImg.style.removeProperty("--rx");
    });
  }

  // ---- The deck list in the hero: cards are drawn as you watch ----
  (function () {
    var list = $("[data-deck]");
    if (!list) return;
    var handEl = $("[data-hand]"), leftEl = $("[data-left]");
    var cards = $$("li", list).map(function (li) {
      var name = li.textContent.trim();
      var n = +li.getAttribute("data-n");
      li.textContent = "";
      li.className = "bar";
      var art = document.createElement("span");
      art.className = "art";
      art.style.backgroundImage = "url(https://art.hearthstonejson.com/v1/tiles/" + li.getAttribute("data-card") + ".png)";
      var cost = document.createElement("span");
      cost.className = "cost";
      cost.textContent = li.getAttribute("data-cost");
      var label = document.createElement("span");
      label.className = "name";
      label.textContent = name;
      var count = document.createElement("span");
      count.className = "count";
      li.append(art, cost, label, count);
      var card = { li: li, count: count, full: n, n: n };
      paint(card);
      return card;
    });
    var total = cards.reduce(function (s, c) { return s + c.full; }, 0);
    var hand = +handEl.textContent, left = total;

    function paint(c) {
      c.count.textContent = c.n > 1 ? c.n : "";
      c.li.classList.toggle("out", c.n === 0);
    }
    function counts() {
      handEl.textContent = hand;
      leftEl.textContent = left;
    }
    function draw() {
      var open = cards.filter(function (c) { return c.n > 0; });
      var c = open[Math.floor(Math.random() * open.length)];
      c.n--; left--; hand++;
      paint(c);
      c.li.classList.remove("flash");
      void c.li.offsetWidth; // restart the sweep
      c.li.classList.add("flash");
      counts();
      // ...and a card is played from the hand a moment later.
      setTimeout(function () { if (hand > 3) { hand -= 1 + (Math.random() < 0.3 ? 1 : 0); counts(); } }, 1100);
    }
    function reshuffle() {
      cards.forEach(function (c) { c.n = c.full; paint(c); });
      left = total; hand = 3; counts();
    }

    if (calm) return;
    var timer = null;
    function tick() {
      if (left <= 4) { setTimeout(reshuffle, 900); timer = setTimeout(tick, 2600); return; }
      draw();
      timer = setTimeout(tick, 2300);
    }
    // Only while the hero is on screen.
    if ("IntersectionObserver" in window) {
      new IntersectionObserver(function (entries) {
        entries.forEach(function (e) {
          if (e.isIntersecting && !timer) timer = setTimeout(tick, 1600);
          if (!e.isIntersecting && timer) { clearTimeout(timer); timer = null; }
        });
      }).observe(list);
    }
  })();

  // ---- Bob's Buddy, combat after combat ----
  (function () {
    var panel = $("[data-bb]");
    if (!panel) return;
    var fights = [
      { win: 62.4, tie: 9.1, loss: 28.5, wl: 3.2, ll: 0 },
      { win: 31.7, tie: 12.6, loss: 55.7, wl: 0, ll: 8.4 },
      { win: 84.9, tie: 4.3, loss: 10.8, wl: 21.6, ll: 0 },
      { win: 47.3, tie: 18.2, loss: 34.5, wl: 1.1, ll: 0.6 }
    ];
    var el = {
      win: $("[data-bb-win]", panel), tie: $("[data-bb-tie]", panel), loss: $("[data-bb-loss]", panel),
      wl: $("[data-bb-wl]", panel), ll: $("[data-bb-ll]", panel),
      bw: $("[data-bb-bw]", panel), bt: $("[data-bb-bt]", panel), bl: $("[data-bb-bl]", panel)
    };
    var now = { win: 0, tie: 0, loss: 0, wl: 0, ll: 0 };
    var pct = function (v) { return v.toFixed(1) + "%"; };

    function show(f) {
      var from = Object.assign({}, now);
      tween(0, 1, 1000, function (t) {
        ["win", "tie", "loss", "wl", "ll"].forEach(function (k) { now[k] = from[k] + (f[k] - from[k]) * t; });
        el.win.textContent = pct(now.win);
        el.tie.textContent = pct(now.tie);
        el.loss.textContent = pct(now.loss);
        el.wl.textContent = pct(now.wl) + " lethal";
        el.ll.textContent = pct(now.ll) + " lethal";
      });
      el.bw.style.width = f.win + "%";
      el.bt.style.width = f.tie + "%";
      el.bl.style.width = f.loss + "%";
    }

    var i = 0, timer = null;
    function next() { show(fights[i]); i = (i + 1) % fights.length; timer = setTimeout(next, 4200); }
    if (calm) { show(fights[0]); return; }
    if ("IntersectionObserver" in window) {
      new IntersectionObserver(function (entries) {
        entries.forEach(function (e) {
          if (e.isIntersecting && !timer) next();
          if (!e.isIntersecting && timer) { clearTimeout(timer); timer = null; }
        });
      }, { rootMargin: "0px 0px -10% 0px" }).observe(panel);
    } else {
      show(fights[0]);
    }
  })();

  // ---- The window's screens, as tabs ----
  (function () {
    var tabs = $$("[data-shot]");
    var img = $("[data-screen]");
    if (!tabs.length || !img) return;

    function select(tab, focus) {
      if (tab.getAttribute("aria-selected") === "true") return;
      tabs.forEach(function (t) {
        var on = t === tab;
        t.setAttribute("aria-selected", on);
        t.tabIndex = on ? 0 : -1;
      });
      if (focus) tab.focus();
      img.classList.add("swap");
      setTimeout(function () {
        var shown = function () { img.classList.remove("swap"); };
        img.onload = shown;
        img.onerror = shown;
        img.src = tab.getAttribute("data-shot");
        img.alt = tab.getAttribute("data-alt");
        if (img.complete) shown();
      }, calm ? 0 : 230);
    }

    tabs.forEach(function (t, i) {
      t.tabIndex = t.getAttribute("aria-selected") === "true" ? 0 : -1;
      t.addEventListener("click", function () { select(t); });
      t.addEventListener("keydown", function (e) {
        var j = null;
        if (e.key === "ArrowRight") j = (i + 1) % tabs.length;
        if (e.key === "ArrowLeft") j = (i - 1 + tabs.length) % tabs.length;
        if (e.key === "Home") j = 0;
        if (e.key === "End") j = tabs.length - 1;
        if (j !== null) { e.preventDefault(); select(tabs[j], true); }
      });
    });

    // Fetch the other screens once the viewer is near, so switching is instant.
    onceVisible(img, function () {
      tabs.forEach(function (t) { new Image().src = t.getAttribute("data-shot"); });
    }, "300px 0px");
  })();

  // ---- Which section you're in, in the top bar ----
  (function () {
    var links = $$(".links a[href^='#']");
    if (!links.length || !("IntersectionObserver" in window)) return;
    var byId = {};
    links.forEach(function (a) { byId[a.getAttribute("href").slice(1)] = a; });
    var io = new IntersectionObserver(function (entries) {
      entries.forEach(function (e) {
        if (!e.isIntersecting) return;
        links.forEach(function (a) { a.classList.remove("active"); a.removeAttribute("aria-current"); });
        var a = byId[e.target.id];
        if (a) { a.classList.add("active"); a.setAttribute("aria-current", "true"); }
      });
    }, { rootMargin: "-45% 0px -50% 0px" });
    Object.keys(byId).forEach(function (id) {
      var s = document.getElementById(id);
      if (s) io.observe(s);
    });
    // Back at the top, no section is current.
    var hero = document.getElementById("top");
    if (hero) {
      new IntersectionObserver(function (entries) {
        if (entries[0].isIntersecting) links.forEach(function (a) { a.classList.remove("active"); a.removeAttribute("aria-current"); });
      }, { rootMargin: "-45% 0px -50% 0px" }).observe(hero);
    }
  })();
})();
