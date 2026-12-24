// The few things the site does by itself: the reader's own download first, the home's pictures (the
// frame takes the colour of the console shown, as in the app), the guide's menu and its search.
(function () {
  "use strict"
  const $ = s => document.querySelector(s), all = s => [...document.querySelectorAll(s)]

  // The download for this computer comes first. A phone gets no preference.
  const ua = navigator.userAgent
  const os = /Android|iPhone|iPad|Mobile/.test(ua) ? "" : /Windows/.test(ua) ? "windows" : /Mac OS/.test(ua) ? "mac" : /Linux/.test(ua) ? "linux" : ""
  const mine = os && $(`.btn[data-os="${os}"]`)
  if (mine) mine.classList.add("mine")

  const img = $("#screen-img")
  all(".pills button").forEach((b, n, list) => b.addEventListener("click", () => {
    list.forEach(o => o.setAttribute("aria-pressed", String(o === b)))
    img.src = b.dataset.shot
    img.alt = b.dataset.alt
    document.documentElement.style.setProperty("--tint", b.dataset.tint)
  }))

  // The guide's menu: open beside the page, folded above it on a phone.
  const menu = $(".menu")
  if (menu) {
    const wide = matchMedia("(min-width: 861px)")
    const fit = () => { menu.open = wide.matches }
    fit()
    wide.addEventListener("change", fit)
  }

  const box = $("#q"), found = $("#found")
  if (!box) return
  let index = null
  const load = () => index || (index = fetch("search.json").then(r => r.json()).catch(() => { index = null; return [] }))
  const plain = s => s.toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "")
  box.addEventListener("focus", load, { once: true })
  box.addEventListener("input", async () => {
    const asked = box.value, words = plain(asked).split(/\s+/).filter(w => w.length > 1)
    if (!words.length) { found.hidden = true; return }
    const rows = await load()
    if (box.value !== asked) return
    const hits = rows.map(r => {
      const h = plain(r.h), t = plain(r.t), p = plain(r.p)
      let score = 0
      for (const w of words) {
        const s = (h.includes(w) ? 10 : 0) + (p.includes(w) ? 4 : 0) + Math.min(3, t.split(w).length - 1)
        if (!s) return null
        score += s
      }
      return { r, score }
    }).filter(Boolean).sort((a, b) => b.score - a.score).slice(0, 8)
    found.replaceChildren(...(hits.length ? hits.map(({ r }) => {
      const li = document.createElement("li"), a = document.createElement("a"), small = document.createElement("small")
      a.href = r.u || "./"
      a.textContent = r.h
      small.textContent = r.p
      if (r.h !== r.p) a.append(small)
      li.append(a)
      return li
    }) : [Object.assign(document.createElement("li"), { className: "none", textContent: "Nothing found. Try another word." })]))
    found.hidden = false
  })
  box.addEventListener("keydown", e => {
    if (e.key === "Escape") { box.value = ""; found.hidden = true }
    if (e.key === "Enter") { const a = found.querySelector("a"); if (a && !found.hidden) a.click() }
  })
})()
