import { invoke } from "@tauri-apps/api/core";

const isMac = /Mac/i.test(navigator.platform);
const fa = /^fa\b/i.test(navigator.language || "");
if (fa) document.documentElement.dir = "rtl";

const k = (...keys: string[]) => `<span dir="ltr">${keys.map((x) => `<kbd>${x}</kbd>`).join("")}</span>`;
const mod = isMac ? ["⌃", "⌥"] : ["Ctrl", "Alt"];

const T = fa
  ? {
      title: "به پیشی خوش آمدی 🐾",
      sub: "گربه‌ای کوچک که روی صفحه‌ات می‌نشیند و با تو تایپ می‌کند.",
      permT: "قدم اول: اجازه‌ی دسترسی",
      perm: "System Settings ← Privacy &amp; Security ← <b>Input Monitoring</b> و Pishi را روشن کن. چند ثانیه بعد گربه با تایپ تو همراه می‌شود.",
      playT: "بازی با پیشی",
      play: ["<b>بکش و جابه‌جا کن:</b> گربه را هرجای صفحه که خواستی ببر.", "<b>نوازش:</b> روی سرش کلیک کن و نگه دار 😊", "چشم‌هایش موس تو را دنبال می‌کنند، و اگر تنهایش بگذاری خیال‌پردازی می‌کند و بعد می‌خوابد."],
      optT: "تنظیمات — روی گربه راست‌کلیک کن (یا آیکون پیشی در نوار بالا)",
      opts: ["<b>Lie on a window when dropped on its top edge:</b> گربه را بکش و نزدیک لبه‌ی بالای یک پنجره رها کن تا همان‌جا رویش لم بدهد و با پنجره جابه‌جا شود", "<b>Pose:</b> نشسته پشت کیبورد، یا لم‌داده روی پهلو", "<b>Gets tired when typing a lot:</b> بعد از ۱۰ حرف پشت سر هم دستش را بالا می‌برد و محکم می‌کوبد، بعد از ۲۰ حرف خسته می‌شود و نفس‌نفس می‌زند، و بعد از ۳۰ حرف لم می‌دهد، آرام تایپ می‌کند و گاهی یک حرف را جا می‌اندازد (پیش‌فرض روشن)", "<b>Check for updates…:</b> نسخه‌ی جدید را خودش دانلود و نصب می‌کند و دوباره باز می‌شود", "<b>Snowdesk:</b> اگر برنامه‌ی برف روشن باشد، روی سرش برف می‌نشیند و در خواب از سرما می‌لرزد", "<b>Coat:</b> ۱۳ رنگ و طرح، مثل Noir، Siamese و Calico", "<b>Opacity</b> (شفافیت) و <b>Mini size</b> (اندازه‌ی کوچک)", "<b>Always on top:</b> همیشه روی بقیه‌ی پنجره‌ها", "<b>Eyes follow mouse:</b> دنبال کردن موس با چشم", "<b>Green screen:</b> پس‌زمینه‌ی سبز برای استریم", "<b>Move to corner:</b> برگرداندن گربه به گوشه‌ی صفحه"],
      keysT: "میانبرها",
      keys: [[k(...mod, "P"), "حالت حریم خصوصی: فقط دست چپ/راست را نشان می‌دهد، نه کلید و حرف را"], [k(...mod, "L"), "قفل: کلیک‌ها از روی گربه رد می‌شوند"]],
      note: "پیشی هیچ کلیدی را ذخیره یا ارسال نمی‌کند و به اینترنت وصل نمی‌شود. این راهنما همیشه از منو قابل دسترسی است.",
      ok: "فهمیدم!",
    }
  : {
      title: "Welcome to Pishi 🐾",
      sub: "A tiny cat that sits on your screen and types along with you.",
      permT: "First step: allow input access",
      perm: "Open System Settings → Privacy &amp; Security → <b>Input Monitoring</b> and turn on Pishi. A few seconds later the cat follows your typing.",
      playT: "Playing with Pishi",
      play: ["<b>Drag</b> the cat anywhere on your screen.", "<b>Pat it:</b> press and hold its head 😊", "Its eyes follow your mouse; leave it alone and it daydreams, then falls asleep."],
      optT: "Options — right-click the cat (or the Pishi icon in the menu bar)",
      opts: ["<b>Lie on a window when dropped on its top edge:</b> drag the cat and let go near the top edge of a window; it lies down right there and rides along with the window", "<b>Pose:</b> sitting at the keyboard, or lounging on its side", "<b>Gets tired when typing a lot:</b> after 10 keys in a row it raises its paw and thumps the keys, after 20 it gets a tired face and pants, after 30 it lies down, types slowly and misses a key now and then (on by default)", "<b>Check for updates…:</b> downloads and installs a new version by itself and reopens", "<b>Snowdesk:</b> when the snow app is snowing, snow settles on its head and asleep it shivers with cold", "<b>Coat:</b> 13 coats, like Noir, Siamese and Calico", "<b>Opacity</b> and <b>Mini size</b>", "<b>Always on top</b> of other windows", "<b>Eyes follow mouse</b>", "<b>Green screen</b> background for streaming", "<b>Move to corner</b> if you lose it"],
      keysT: "Shortcuts",
      keys: [[k(...mod, "P"), "Privacy mode: shows only which paw, never the key or letter"], [k(...mod, "L"), "Lock: clicks pass straight through the cat"]],
      note: "Pishi never stores or sends your keystrokes and makes no network requests. You can open this guide again from the menu.",
      ok: "Got it!",
    };

if (!isMac) T.optT = T.optT.replace(fa ? "نوار بالا" : "menu bar", fa ? "سینی سیستم" : "system tray");

document.getElementById("app")!.innerHTML = `
  <header><img src="/icon.png" alt=""><div><h1>${T.title}</h1><p>${T.sub}</p></div></header>
  ${isMac ? `<section class="warn"><h2>${T.permT}</h2><div style="font-size:13px;color:#5a4a2a">${T.perm}</div></section>` : ""}
  <section><h2>${T.playT}</h2><ul>${T.play.map((x) => `<li>${x}</li>`).join("")}</ul></section>
  <section><h2>${T.optT}</h2><ul>${T.opts.map((x) => `<li>${x}</li>`).join("")}</ul></section>
  <section><h2>${T.keysT}</h2><div class="keys">${T.keys.map(([a, b]) => `<div class="k">${a}<span>${b}</span></div>`).join("")}</div></section>
  <p class="note">${T.note}</p>
  <button id="ok">${T.ok}</button>`;

document.getElementById("ok")!.addEventListener("click", () => invoke("guide_done").catch(() => window.close()));
