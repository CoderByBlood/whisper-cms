// Shows every page in a frame, narrow and wide, light and dark, and lets axe-core look at it. The answer goes
// into the text of #answer, which the guardrail reads from the page as Chromium writes it.
(async function () {
  "use strict";
  const RULES = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"];
  const checker = document.getElementById("axe").textContent;
  const pages = JSON.parse(document.getElementById("pages").textContent);

  // Has the page itself change to `mode`, with its own button if it has one.
  function show(page, mode) {
    const button = page.getElementById("mode");
    if (button && (button.getAttribute("aria-pressed") === "true") !== (mode === "dark")) button.click();
    const chosen = page.documentElement.dataset.mode || "light";
    return chosen === mode ? [] : ["the button does not change the page to " + mode + " mode"];
  }

  // Whether the built-in page in `frame`, which has no button, has the mode of the system, which is `mode` there.
  function follow(frame, mode) {
    const dark = frame.contentWindow.matchMedia("(prefers-color-scheme: dark)").matches;
    return dark === (mode === "dark") ? [] : ["the browser does not show it in " + mode + " mode"];
  }

  // What a telephone loads of each picture that `page` offers in several widths: at most a third of the pixels of
  // the widest. The pages are shown with the three dots to a pixel that telephones have.
  function heavy(page) {
    const problems = [];
    for (const image of page.images) {
      const all = image.srcset.split(", ").map(function (one) {
        const at = one.lastIndexOf(" ");
        return { address: one.slice(0, at), width: parseInt(one.slice(at + 1), 10) };
      });
      const widest = Math.max(...all.map((one) => one.width));
      const taken = all.find((one) => one.address === image.currentSrc);
      if (!image.srcset || widest < 2000) continue;
      if (!taken) problems.push("none of the widths of the picture is loaded: " + image.outerHTML);
      else if (3 * taken.width * taken.width > widest * widest)
        problems.push("a telephone loads the picture with " + taken.width + " pixels: " + image.outerHTML);
    }
    return problems;
  }

  async function look(name, html, width, mode) {
    const builtIn = name.startsWith("built-in ");
    const frame = document.createElement("iframe");
    if (builtIn) frame.style.colorScheme = mode;
    frame.style.width = width + "px";
    frame.style.height = "800px";
    frame.style.border = "0";
    frame.srcdoc = html;
    await new Promise(function (done) {
      frame.onload = done;
      document.body.append(frame);
    });
    const page = frame.contentDocument;
    const problems = builtIn ? follow(frame, mode) : name ? show(page, mode) : [];
    const within = frame.contentWindow.innerWidth;
    const needed = page.documentElement.scrollWidth;
    if (needed > within) problems.push("the page is " + needed + " pixels wide in a frame of " + within);
    if (width < 400) problems.push(...heavy(page));
    const script = page.createElement("script");
    script.textContent = checker;
    page.head.append(script);
    const found = await frame.contentWindow.axe.run(page, { runOnly: RULES });
    for (const rule of found.violations) {
      for (const node of rule.nodes) problems.push(rule.id + ": " + rule.help + ": " + node.html);
    }
    frame.remove();
    return { page: name, width: width, mode: mode, problems: problems, passed: found.passes.length };
  }

  let answer;
  try {
    const views = [];
    for (const [name, html] of pages) {
      for (const width of [320, 1280]) {
        for (const mode of ["light", "dark"]) views.push(await look(name, html, width, mode));
      }
    }
    answer = { views: views };
  } catch (error) {
    answer = { error: String(error) };
  }
  // Nothing in it is written in another way in HTML.
  const text = JSON.stringify(answer).replace(/[<>&\u00a0]/g, function (one) {
    return "\\u" + one.charCodeAt(0).toString(16).padStart(4, "0");
  });
  document.getElementById("answer").textContent = "BEGIN" + text + "END";
})();
