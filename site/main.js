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
    // data-github="/issues" and the like point under the repository.
    $$("[data-github]").forEach(function (a) { a.href = base + (a.getAttribute("data-github") || ""); });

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
  // data-accent="2" colours the last two words.
  $$("h1[data-split]").forEach(function (h) {
    var words = h.textContent.trim().split(/\s+/);
    var accent = words.length - (+h.getAttribute("data-accent") || 0);
    h.textContent = "";
    h.setAttribute("aria-label", words.join(" "));
    words.forEach(function (w, i) {
      var s = document.createElement("span");
      s.className = i >= accent ? "w accent" : "w";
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

  // ---- The window in the hero: leaning back at the top, standing up as you
  // scroll, and turning a little toward the cursor ----
  (function () {
    var stage = $("[data-tilt]");
    var frame = stage && $(".frame", stage);
    if (!frame || calm) return;
    var px = 0, py = 0, pending = null;
    function apply() {
      pending = null;
      var up = Math.max(0, Math.min(1, window.scrollY / 460));
      frame.style.setProperty("--rx", ((1 - up) * 12 - py * 4).toFixed(2) + "deg");
      frame.style.setProperty("--ry", (px * 5).toFixed(2) + "deg");
    }
    function queue() { if (!pending) pending = requestAnimationFrame(apply); }
    window.addEventListener("scroll", queue, { passive: true });
    if (finePointer) {
      stage.addEventListener("pointermove", function (e) {
        var r = stage.getBoundingClientRect();
        px = (e.clientX - r.left) / r.width - 0.5;
        py = (e.clientY - r.top) / r.height - 0.5;
        queue();
      });
      stage.addEventListener("pointerleave", function () { px = 0; py = 0; queue(); });
    }
    apply();
  })();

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

  // ---- Card art behind the rows that name a card ----
  $$("[data-art]").forEach(function (el) {
    el.style.setProperty("--art", "url(https://art.hearthstonejson.com/v1/256x/" + el.getAttribute("data-art") + ".jpg)");
  });

  // ---- Bob's Buddy, combat after combat (each panel on its own) ----
  (function () {
    var panels = $$("[data-bb]");
    if (!panels.length) return;
    var fights = [
      { win: 62.4, tie: 9.1, loss: 28.5, wl: 3.2, ll: 0 },
      { win: 31.7, tie: 12.6, loss: 55.7, wl: 0, ll: 8.4 },
      { win: 84.9, tie: 4.3, loss: 10.8, wl: 21.6, ll: 0 },
      { win: 47.3, tie: 18.2, loss: 34.5, wl: 1.1, ll: 0.6 }
    ];
    var pct = function (v) { return v.toFixed(1) + "%"; };

    panels.forEach(function (panel, n) {
      var el = {
        win: $("[data-bb-win]", panel), tie: $("[data-bb-tie]", panel), loss: $("[data-bb-loss]", panel),
        wl: $("[data-bb-wl]", panel), ll: $("[data-bb-ll]", panel),
        bw: $("[data-bb-bw]", panel), bt: $("[data-bb-bt]", panel), bl: $("[data-bb-bl]", panel)
      };
      var now = { win: 0, tie: 0, loss: 0, wl: 0, ll: 0 };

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

      // Each panel starts on a different fight, so two on screen never match.
      var i = (n * 2) % fights.length, timer = null;
      function next() { show(fights[i]); i = (i + 1) % fights.length; timer = setTimeout(next, 4200); }
      if (calm) { show(fights[i]); return; }
      if ("IntersectionObserver" in window) {
        new IntersectionObserver(function (entries) {
          entries.forEach(function (e) {
            if (e.isIntersecting && !timer) next();
            if (!e.isIntersecting && timer) { clearTimeout(timer); timer = null; }
          });
        }, { rootMargin: "0px 0px -10% 0px" }).observe(panel);
      } else {
        show(fights[i]);
      }
    });
  })();

  // ---- The slides at the top: one after another, or as you choose ----
  (function () {
    var stage = $("[data-slides]");
    if (!stage) return;
    var track = $("[data-track]", stage);
    var slides = $$(".slide", track);
    var dotsBox = $("[data-dots]", stage);
    var caption = $("[data-caption]", stage);
    var pauseBtn = $("[data-pause]", stage);
    var at = 0;
    stage.style.setProperty("--slide-ms", "6500ms");
    stage.setAttribute("data-at", "0");

    // The composed slides are drawn 1150 wide and scaled to the frame.
    function fit() { track.style.setProperty("--k", (track.clientWidth / 1150).toFixed(4)); }
    fit();
    if ("ResizeObserver" in window) new ResizeObserver(fit).observe(track);
    else window.addEventListener("resize", fit);

    var dots = slides.map(function (s, i) {
      var b = document.createElement("button");
      b.type = "button";
      b.className = i === 0 ? "dot on" : "dot";
      b.setAttribute("aria-label", "Slide " + (i + 1) + ": " + s.getAttribute("data-title"));
      if (i === 0) b.setAttribute("aria-current", "true");
      b.appendChild(document.createElement("i"));
      b.addEventListener("click", function () { go(i, i > at ? 1 : -1, true); });
      dotsBox.appendChild(b);
      if (i) s.setAttribute("aria-hidden", "true");
      return b;
    });

    function go(n, dir, byHand) {
      n = (n + slides.length) % slides.length;
      if (n === at) return;
      var from = slides[at], to = slides[n];
      // The new slide comes in from the side you're heading to; the old one leaves the other way.
      to.style.transition = "none";
      to.style.setProperty("--from", dir > 0 ? "4%" : "-4%");
      void to.offsetWidth;
      to.style.transition = "";
      from.style.setProperty("--from", dir > 0 ? "-4%" : "4%");
      from.classList.remove("on");
      from.setAttribute("aria-hidden", "true");
      to.classList.add("on");
      to.removeAttribute("aria-hidden");
      dots[at].classList.remove("on");
      dots[at].removeAttribute("aria-current");
      dots[n].classList.add("on");
      dots[n].setAttribute("aria-current", "true");
      at = n;
      stage.setAttribute("data-at", n);

      // Read out only when it was your choice, not every few seconds.
      caption.setAttribute("aria-live", byHand || stage.classList.contains("stopped") ? "polite" : "off");
      var title = document.createElement("b");
      title.textContent = to.getAttribute("data-title");
      var text = document.createElement("span");
      text.textContent = to.getAttribute("data-text");
      caption.textContent = "";
      caption.append(title, text);
      caption.classList.remove("swap");
      void caption.offsetWidth;
      caption.classList.add("swap");
    }

    $("[data-prev]", stage).addEventListener("click", function () { go(at - 1, -1, true); });
    $("[data-next]", stage).addEventListener("click", function () { go(at + 1, 1, true); });
    stage.addEventListener("keydown", function (e) {
      if (e.key === "ArrowRight") { e.preventDefault(); go(at + 1, 1, true); }
      if (e.key === "ArrowLeft") { e.preventDefault(); go(at - 1, -1, true); }
    });

    // The bar filling in the current dot is the timer: when it's full, the next slide.
    dotsBox.addEventListener("animationend", function (e) {
      if (e.target.parentNode === dots[at]) go(at + 1, 1, false);
    });

    // Held while the pointer or focus is on the slides, or they're out of sight.
    var reasons = {};
    function hold(why, on) {
      if (on) reasons[why] = true; else delete reasons[why];
      stage.classList.toggle("hold", Object.keys(reasons).length > 0);
    }
    if (finePointer) {
      stage.addEventListener("pointerenter", function () { hold("pointer", true); });
      stage.addEventListener("pointerleave", function () { hold("pointer", false); });
    }
    stage.addEventListener("focusin", function () { hold("focus", true); });
    stage.addEventListener("focusout", function (e) { if (!stage.contains(e.relatedTarget)) hold("focus", false); });
    document.addEventListener("visibilitychange", function () { hold("hidden", document.hidden); });
    if ("IntersectionObserver" in window) {
      new IntersectionObserver(function (entries) { hold("away", !entries[0].isIntersecting); }, { threshold: 0.25 }).observe(track);
    }

    // Stopped for good with the pause button, or from the start for those who'd rather not have motion.
    function stop(on) {
      stage.classList.toggle("stopped", on);
      pauseBtn.setAttribute("aria-label", on ? "Play the slides" : "Pause the slides");
    }
    pauseBtn.addEventListener("click", function () { stop(!stage.classList.contains("stopped")); });
    if (calm) stop(true);

    // Swipe on a phone.
    var sx = null, sy = 0;
    track.addEventListener("pointerdown", function (e) { sx = e.clientX; sy = e.clientY; });
    track.addEventListener("pointerup", function (e) {
      if (sx === null) return;
      var dx = e.clientX - sx, dy = e.clientY - sy;
      sx = null;
      if (Math.abs(dx) > 44 && Math.abs(dx) > Math.abs(dy) * 1.4) go(at + (dx < 0 ? 1 : -1), dx < 0 ? 1 : -1, true);
    });
    track.addEventListener("pointercancel", function () { sx = null; });
    track.addEventListener("dragstart", function (e) { e.preventDefault(); });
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
