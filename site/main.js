(function () {
  "use strict";

  var calm = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  var finePointer = window.matchMedia("(pointer: fine)").matches;
  var $ = function (sel, root) { return (root || document).querySelector(sel); };
  var $$ = function (sel, root) { return Array.prototype.slice.call((root || document).querySelectorAll(sel)); };
  var easeOut = function (t) { return 1 - Math.pow(1 - t, 3); };
  // Which notice is showing; the page's first script hides it if this one was closed.
  var NOTICE = "0.1.1";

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
          showHash(exe);
        }
        $$("[data-version]").forEach(function (el) { el.textContent = parts.join(" · "); });
        // What's new names the version it was written for: a later one gets a line and a link.
        var newer = $("[data-newer]");
        if (newer && release.tag_name && release.tag_name !== newer.getAttribute("data-newer") &&
            /^https:\/\/github\.com\//.test(release.html_url || "")) {
          var a = document.createElement("a");
          a.href = release.html_url;
          a.textContent = "its notes on GitHub";
          newer.textContent = release.tag_name + " is out since this page was written: see ";
          newer.appendChild(a);
          newer.appendChild(document.createTextNode("."));
          newer.hidden = false;
        }
      })
      .catch(function () {});

    // The download page: GitHub's SHA-256 of the .exe ("sha256:…" on each file of a
    // release), as a PowerShell line that says True when the downloaded file matches.
    function showHash(exe) {
      var box = $("[data-hash]");
      var hash = /^sha256:([0-9a-f]{64})$/i.exec(exe.digest || "");
      if (!box || !hash || !/^[\w.-]+\.exe$/i.test(exe.name)) return;
      $("[data-sha256]", box).textContent = hash[1];
      $("[data-hash-cmd]", box).textContent =
        '(Get-FileHash "$HOME\\Downloads\\' + exe.name + '").Hash -eq "' + hash[1] + '"';
      $("[data-hash-off]", box).hidden = true;
      $("[data-hash-on]", box).hidden = false;
    }
  })();

  // Copy buttons: the code beside the button.
  $$("[data-copy]").forEach(function (btn) {
    var code = btn.parentNode.querySelector("code");
    var label = btn.textContent;
    btn.addEventListener("click", function () {
      var done = function (text) {
        btn.textContent = text;
        setTimeout(function () { btn.textContent = label; }, 1800);
      };
      if (navigator.clipboard && navigator.clipboard.writeText) {
        navigator.clipboard.writeText(code.textContent).then(function () { done("Copied"); }, function () { select(); done("Press Ctrl+C"); });
      } else {
        select();
        done("Press Ctrl+C");
      }
      function select() {
        var range = document.createRange();
        range.selectNodeContents(code);
        var sel = window.getSelection();
        sel.removeAllRanges();
        sel.addRange(range);
      }
    });
  });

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

  // ---- The menu on a phone: the pages under the top bar ----
  (function () {
    var nav = $("[data-nav]"), btn = $("[data-menu]");
    if (!nav || !btn) return;
    function set(open) {
      nav.classList.toggle("open", open);
      btn.setAttribute("aria-expanded", String(open));
    }
    btn.addEventListener("click", function () { set(!nav.classList.contains("open")); });
    document.addEventListener("keydown", function (e) {
      if (e.key === "Escape" && nav.classList.contains("open")) { set(false); btn.focus(); }
    });
    document.addEventListener("click", function (e) {
      if (nav.classList.contains("open") && !nav.contains(e.target)) set(false);
    });
  })();

  // ---- Deck bars, as HDT draws them ----
  // <li data-card data-cost data-n>Name</li> becomes a bar with the card's tile;
  // without data-card it's a marked card (the opponent's hand), shown as text.
  function makeBar(li) {
    var name = li.textContent.trim();
    var n = +li.getAttribute("data-n");
    var id = li.getAttribute("data-card");
    li.textContent = "";
    li.className = id ? "bar" : "bar mark";
    var art = document.createElement("span");
    art.className = "art";
    if (id) art.style.backgroundImage = "url(https://art.hearthstonejson.com/v1/tiles/" + id + ".png)";
    var cost = document.createElement("span");
    cost.className = "cost";
    cost.textContent = li.getAttribute("data-cost");
    var label = document.createElement("span");
    label.className = "name";
    label.textContent = name;
    var count = document.createElement("span");
    count.className = "count";
    li.append(art, cost, label, count);
    var bar = { li: li, count: count, full: n, n: n, legend: li.getAttribute("data-rarity") === "legendary" };
    paintBar(bar);
    return bar;
  }
  // The count box: copies left, or a star on a legendary.
  function paintBar(c) {
    c.count.textContent = c.n > 1 ? c.n : c.legend && c.n === 1 ? "★" : "";
    c.li.classList.toggle("out", c.n === 0);
  }
  $$("[data-bars] li").forEach(makeBar);

  // ---- The deck list in the hero: cards are drawn as you watch ----
  (function () {
    var list = $("[data-deck]");
    if (!list) return;
    var handEl = $("[data-hand]"), leftEl = $("[data-left]");
    var cards = $$("li", list).map(makeBar);
    var total = cards.reduce(function (s, c) { return s + c.full; }, 0);
    var hand = +handEl.textContent, left = total;

    function counts() {
      handEl.textContent = hand;
      leftEl.textContent = left;
    }
    function draw() {
      var open = cards.filter(function (c) { return c.n > 0; });
      var c = open[Math.floor(Math.random() * open.length)];
      c.n--; left--; hand++;
      paintBar(c);
      c.li.classList.remove("flash");
      void c.li.offsetWidth; // restart the sweep
      c.li.classList.add("flash");
      counts();
      // ...and a card is played from the hand a moment later.
      setTimeout(function () { if (hand > 3) { hand -= 1 + (Math.random() < 0.3 ? 1 : 0); counts(); } }, 1100);
    }
    function reshuffle() {
      cards.forEach(function (c) { c.n = c.full; paintBar(c); });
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

  // Runs `tick` every `ms` (a number, or a function giving one) while `el` is on
  // screen and the tab is showing.
  function loopWhileVisible(el, ms, tick) {
    var timer = null, seen = false;
    var wait = typeof ms === "function" ? ms : function () { return ms; };
    function run() { tick(); timer = setTimeout(run, wait()); }
    function start() { if (!timer && seen && !document.hidden) timer = setTimeout(run, wait()); }
    function stop() { clearTimeout(timer); timer = null; }
    document.addEventListener("visibilitychange", function () { if (document.hidden) stop(); else start(); });
    if ("IntersectionObserver" in window) {
      new IntersectionObserver(function (entries) {
        entries.forEach(function (e) { seen = e.isIntersecting; if (seen) start(); else stop(); });
      }).observe(el);
    } else {
      seen = true; start();
    }
    return { restart: function () { stop(); start(); } };
  }

  // ---- The notice under the bar can be closed: it stays closed from page to page
  // until the tab is closed (kept in the tab's session storage, never sent anywhere) ----
  $$("[data-dismiss]").forEach(function (b) {
    b.addEventListener("click", function () {
      var n = b.closest("[data-notice]");
      if (n) n.classList.add("gone");
      try { sessionStorage.setItem("hst-notice", NOTICE); } catch (e) { /* storage off: closed on this page only */ }
    });
  });

  // ---- The banner's numbers: two columns stepping down along the slant ----
  (function () {
    var box = $("[data-chips]");
    if (!box || calm) return;
    var pool = $$("li", box);
    var STEP = 58, SLANT = 6, ROWS = 4; // four rows show; one waits above, one fades out below
    // Fills a chip with a copy of its column's next number from the page's own list.
    function fill(li, col) {
      var src = col.items[col.next++ % col.items.length];
      li.textContent = "";
      Array.prototype.forEach.call(src.childNodes, function (n) { li.appendChild(n.cloneNode(true)); });
    }
    box.textContent = "";
    box.classList.add("moving");

    function place(c) {
      var x = c.col.x + (ROWS - c.slot) * SLANT, y = c.col.y + c.slot * STEP;
      c.li.style.transform = "translate(" + x + "px," + y + "px)";
      c.li.classList.toggle("fade", c.slot < 0 || c.slot >= ROWS);
    }
    // Two columns where there is room for them, one on a phone. Each column has its
    // own numbers, one more than its chips, so the chip coming back in at the top
    // always takes the number that just left at the bottom: never one still showing.
    var cols = [{ x: 0, y: 0 }];
    if (box.clientWidth >= 340) cols.push({ x: 172, y: STEP / 2 });
    var per = Math.floor(pool.length / cols.length);
    cols.forEach(function (col, k) {
      col.items = pool.slice(k * per, (k + 1) * per);
      col.next = 0;
      col.chips = [];
      for (var slot = ROWS; slot >= -1; slot--) { // bottom first, so the order runs downward
        var li = document.createElement("li");
        fill(li, col);
        box.appendChild(li);
        var c = { li: li, col: col, slot: slot };
        col.chips.push(c);
        place(c);
      }
    });

    function step(col) {
      var gone = null;
      col.chips.forEach(function (c) {
        if (c.slot >= ROWS) { gone = c; return; }
        c.slot++;
        place(c);
      });
      // The one already faded out below goes back to the top with the next number.
      if (gone) {
        gone.li.classList.add("snap");
        gone.slot = -1;
        fill(gone.li, col);
        place(gone);
        void gone.li.offsetWidth;
        gone.li.classList.remove("snap");
      }
    }
    var turn = 0;
    loopWhileVisible(box, cols.length > 1 ? 1400 : 2200, function () { step(cols[turn++ % cols.length]); });
  })();

  // ---- A game as it happens: a turn's two cards, pushed in at the top ----
  (function () {
    var feed = $("[data-feed]");
    if (!feed) return;
    var speedBtn = $("[data-feed-speed]");
    if (calm) { if (speedBtn) speedBtn.hidden = true; return; }
    var turnEl = $("[data-feed-turn]"), seenEl = $("[data-feed-seen]");
    // Your card, its cost, the opponent's card, its cost.
    var game = [
      ["Stonetusk Boar", 1, "Mirror Image", 1],
      ["Frost Shock", 1, "Frostbolt", 2],
      ["Rockbiter Weapon", 2, "Arcane Intellect", 3],
      ["Chillwind Yeti", 4, "Water Elemental", 4],
      ["Hex", 3, "Fireball", 4],
      ["Booty Bay Bodyguard", 5, "Polymorph", 4],
      ["Frostwolf Warlord", 5, "Flamestrike", 7],
      ["Windfury", 2, "Arcane Missiles", 1],
      ["Chillwind Yeti", 4, "Fireball", 4],
      ["Frost Shock", 1, "Frostbolt", 2]
    ];
    var t = 6, fast = false; // the page starts with turns 1 to 6 shown

    function push(li) {
      li.classList.add("in");
      feed.insertBefore(li, feed.firstChild);
      while (feed.children.length > 7) feed.removeChild(feed.lastChild);
    }
    function tick() {
      if (t >= game.length) {
        t = 0;
        var sep = document.createElement("li");
        sep.className = "sep";
        sep.textContent = "A new game";
        push(sep);
        turnEl.textContent = 0; seenEl.textContent = 0;
        return;
      }
      var g = game[t];
      var li = document.createElement("li");
      [["span", "you", g[0]], ["i", "gem", g[1]], ["b", "turn", "T" + (t + 1)], ["i", "gem", g[3]], ["span", "them", g[2]]].forEach(function (p) {
        var e = document.createElement(p[0]);
        e.className = p[1];
        e.textContent = p[2];
        li.appendChild(e);
      });
      push(li);
      t++;
      turnEl.textContent = t;
      seenEl.textContent = t * 2;
    }
    var loop = loopWhileVisible(feed, function () { return fast ? 900 : 2600; }, tick);
    if (speedBtn) speedBtn.addEventListener("click", function () {
      fast = !fast;
      speedBtn.setAttribute("aria-pressed", String(fast));
      loop.restart();
    });
  })();

  // ---- The mulligan card: one keep at a time, its numbers rolling over ----
  (function () {
    var box = $("[data-spot-cards]");
    if (!box) return;
    var cards = [
      { id: "CS2_037", name: "Frost Shock", cost: 1, won: 64, kept: 88 },
      { id: "CS2_045", name: "Rockbiter Weapon", cost: 2, won: 62, kept: 79 },
      { id: "CS2_039", name: "Windfury", cost: 2, won: 50, kept: 40 },
      { id: "EX1_246", name: "Hex", cost: 3, won: 44, kept: 33 },
      { id: "CS2_182", name: "Chillwind Yeti", cost: 4, won: 43, kept: 21 }
    ];
    var artBox = $("[data-spot-art]", box), nameEl = $("[data-spot-name]", box);
    var wonEl = $("[data-spot-won]", box), keptEl = $("[data-spot-kept]", box);
    var rollA = $("[data-roll-a]", box), rollB = $("[data-roll-b]", box);
    var arts = cards.map(function (c, i) {
      var a = document.createElement("i");
      a.style.backgroundImage = "url(https://art.hearthstonejson.com/v1/512x/" + c.id + ".jpg)";
      if (i === 0) a.className = "on";
      artBox.appendChild(a);
      return a;
    });

    function roll(el, text) {
      var old = el.firstElementChild;
      var b = document.createElement("b");
      b.textContent = text;
      b.className = "enter";
      el.appendChild(b);
      void b.offsetWidth;
      b.className = "";
      if (old) {
        old.className = "leave";
        setTimeout(function () { old.remove(); }, 650);
      }
    }
    function show(n) {
      var c = cards[n];
      arts.forEach(function (a, i) { a.classList.toggle("on", i === n); });
      roll(rollA, "#" + (n + 1));
      setTimeout(function () { roll(rollB, c.cost + " mana"); }, 140);
      nameEl.textContent = c.name;
      nameEl.classList.remove("swap");
      void nameEl.offsetWidth;
      nameEl.classList.add("swap");
      wonEl.textContent = c.won + "%";
      keptEl.textContent = c.kept + "%";
    }
    if (calm) return;
    var at = 0;
    loopWhileVisible(box, 3400, function () { at = (at + 1) % cards.length; show(at); });
  })();

  // ---- The home banner's hero and minion cards ----
  // Only where the banner shows them (it hides them on narrower screens), so a phone
  // doesn't download pictures it never shows; and as soon as the window is wide enough.
  (function () {
    var imgs = $$("img[data-render]");
    var wide = window.matchMedia("(min-width: 1061px)");
    if (!imgs.length) return;
    function load() {
      if (!wide.matches) return;
      imgs.forEach(function (img) {
        img.src = "https://art.hearthstonejson.com/v1/render/latest/enUS/256x/" + img.getAttribute("data-render") + ".png";
      });
      if (wide.removeEventListener) wide.removeEventListener("change", load);
    }
    load();
    if (!imgs[0].src && wide.addEventListener) wide.addEventListener("change", load);
  })();

  // ---- Card art behind the rows that name a card (larger for tiles and cards) ----
  // Each picture loads as its row comes near the screen: the counters page alone names 90 cards.
  (function () {
    var els = $$("[data-art], [data-art-lg]");
    function load(el) {
      var lg = el.hasAttribute("data-art-lg");
      el.style.setProperty("--art", "url(https://art.hearthstonejson.com/v1/" + (lg ? "512x/" : "256x/") +
        el.getAttribute(lg ? "data-art-lg" : "data-art") + ".jpg)");
    }
    if (!("IntersectionObserver" in window)) { els.forEach(load); return; }
    var io = new IntersectionObserver(function (entries) {
      entries.forEach(function (e) {
        if (e.isIntersecting) { io.unobserve(e.target); load(e.target); }
      });
    }, { rootMargin: "800px 0px" });
    els.forEach(function (el) {
      // A slide waits outside its clipped track until it's shown, so its art loads at once.
      if (el.closest("[data-slides]")) load(el); else io.observe(el);
    });
  })();

  // ---- The secrets list: ruled out one at a time, as you'd play ----
  (function () {
    var list = $("[data-secrets]");
    if (!list) return;
    var why = $("[data-secrets-why]");
    var bars = $$("li", list).map(makeBar);
    // Each step rules out the secrets marked data-out with its number.
    var steps = [
      "You cast a spell: not Counterspell",
      "Your hero attacked: not Ice Barrier",
      "A minion attacked their hero: not Vaporize. 3 left"
    ];
    function say(text) {
      why.textContent = text;
      why.classList.remove("swap");
      void why.offsetWidth;
      why.classList.add("swap");
    }
    function ruleOut(n) {
      bars.forEach(function (b) {
        if (+b.li.getAttribute("data-out") !== n) return;
        b.n = 0;
        paintBar(b);
        b.li.classList.remove("flash");
        void b.li.offsetWidth;
        b.li.classList.add("flash");
      });
    }
    if (calm) {
      for (var n = 1; n <= steps.length; n++) ruleOut(n);
      why.textContent = "After a spell and two attacks: 3 left";
      return;
    }
    var at = 0;
    loopWhileVisible(list, 2600, function () {
      if (at < steps.length) { ruleOut(at + 1); say(steps[at]); at++; return; }
      bars.forEach(function (b) { b.n = 1; paintBar(b); });
      say("A new secret: 6 it can be");
      at = 0;
    });
  })();

  // ---- The counters page: find one by name or card, or by the class of your deck ----
  (function () {
    var tools = $("[data-ctr-tools]"), list = $("[data-ctr-list]");
    if (!tools || !list) return;
    var items = $$(".ctr", list);
    var find = $("[data-ctr-find]", tools);
    var nEl = $("[data-ctr-n]", tools), ofEl = $("[data-ctr-of]", tools);
    var none = $("[data-ctr-none]"), btns = $$("[data-cls]", tools);
    var cls = "", clsName = "";
    tools.hidden = false;

    // Lower case, without accents, with one kind of apostrophe.
    // Without accents, apostrophes and other marks: "cthun" finds C'Thun, "kiljaeden" Kil'jaeden.
    function norm(s) {
      return s.toLowerCase().normalize("NFD").replace(/[̀-ͯ]/g, "")
        .replace(/['’`]/g, "").replace(/[^a-z0-9]+/g, " ").trim();
    }
    var keys = items.map(function (li) { return norm(li.getAttribute("data-find") || ""); });

    function apply() {
      var q = norm(find.value), shown = 0;
      items.forEach(function (li, i) {
        var has = (li.getAttribute("data-cls") || "").split(" ");
        // A neutral card can go in any deck, so its counters show for every class.
        var forClass = !cls || has.indexOf(cls) >= 0 || has.indexOf("NEUTRAL") >= 0;
        li.hidden = !(forClass && (!q || keys[i].indexOf(q) >= 0));
        if (!li.hidden) shown++;
      });
      nEl.textContent = shown;
      var text = shown === 1 ? "counter" : "counters";
      if (cls) text += " for " + clsName + " decks";
      if (q) text += " matching “" + find.value.trim() + "”";
      ofEl.textContent = text;
      none.hidden = shown > 0;
    }
    function pick(btn) {
      btns.forEach(function (b) { b.setAttribute("aria-pressed", String(b === btn)); });
      cls = btn.getAttribute("data-cls");
      clsName = btn.textContent;
      apply();
    }
    btns.forEach(function (b) { b.addEventListener("click", function () { pick(b); }); });
    find.addEventListener("input", apply);
    $("[data-ctr-reset]").addEventListener("click", function () {
      find.value = "";
      pick(btns[0]);
      find.focus();
    });
  })();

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

})();
