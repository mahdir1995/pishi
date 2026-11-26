export type Coat = {
  fur: string; belly: string; mask: string; patch: string; point: string; paw: string;
  outline: string; inner: string; eye: string; line: string; nose: string; whisker: string;
  kb: string; kbside: string; key: string; keyside: string; lit: string; klabel: string;
  mouse: string; mouseside: string;
  modkey?: string; acc?: string;
};

const base = {
  outline: "rgba(70,40,30,0.38)", inner: "#f7b0c0", eye: "#fffdf6", line: "#2a2430",
  nose: "#ef7f97", whisker: "#3b3340",
  kb: "#3b4150", kbside: "#262a34", key: "#626a7c", keyside: "#454b5a", lit: "#ffd166",
  klabel: "#cdd3df", mouse: "#eef0f5", mouseside: "#b9bfcb",
};

const c = (fur: string, belly: string, extra: Partial<Coat> = {}): Coat => ({
  ...base, fur, belly, mask: belly, patch: "transparent", point: fur, paw: fur, ...extra,
});

const light = { line: "#e4def0", whisker: "#e4def0", outline: "rgba(0,0,0,0.55)" };

// ids must match COATS in src-tauri/src/settings.rs
export const COATS: Record<string, Coat> = {
  ginger: c("#f5ad62", "#fee6c8", { patch: "#ea9445", point: "#ec9a4a" }),
  black: c("#2d2c36", "#3c3b47", { ...light, eye: "#f9e78f", nose: "#b07888", inner: "#8a6474" }),
  noir: c("#1d1c22", "#25242b", {
    ...light, outline: "rgba(0,0,0,0.6)", eye: "#c9d96c", nose: "#4b3b44", inner: "#5c4852",
    kb: "#2a292e", kbside: "#131216", key: "#fbfaf6", keyside: "#d8d4cb", modkey: "#e2ded5",
    acc: "#f4a64a", lit: "#ffc95c", klabel: "#8a857b", mouse: "#fbfaf6", mouseside: "#d8d4cb",
  }),
  white: c("#fcfbf8", "#ffffff", { point: "#f3eee8", whisker: "#8a8494", outline: "rgba(90,80,100,0.32)" }),
  gray: c("#a3a9b4", "#dcdfe5", { patch: "#8d939e" }),
  siamese: c("#f5e9d7", "#fdf7ee", { mask: "#6e4d3c", point: "#5f4133", paw: "#6e4d3c", eye: "#cfe8ff", whisker: "#8f7b6c" }),
  tuxedo: c("#26252d", "#fcfbf8", { ...light, line: "#2a2430", paw: "#fcfbf8", eye: "#c9f2a8", inner: "#946878" }),
  cream: c("#f8e2ba", "#fff6e3", { patch: "#eecd94" }),
  blue: c("#8193aa", "#b1bdcd", { eye: "#bcf2a4", patch: "#71819a" }),
  cocoa: c("#7e5643", "#cba083", { patch: "#694535", whisker: "#eadbd1" }),
  calico: c("#fcf7ef", "#ffffff", { patch: "#ea9445", point: "#33303a", paw: "#fcf7ef" }),
  sakura: c("#f8c9d6", "#ffe8ef", { kb: "#5b4054", kbside: "#3f2b3a", key: "#8e6884", keyside: "#6f4f67", lit: "#fff1a8", mouse: "#fff3f7", mouseside: "#e8c4d1" }),
  mint: c("#ade6d3", "#e7f9f2", { kb: "#30504b", kbside: "#1f3633", key: "#517d75", keyside: "#3b615a", lit: "#ffe28c" }),
};
