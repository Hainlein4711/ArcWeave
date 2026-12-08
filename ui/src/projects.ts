import type { Lang } from "./i18n";

export interface RelatedProject {
  title: Record<Lang, string>;
  subtitle: Record<Lang, string>;
  url: string;
  badge?: Record<Lang, string>;
}

/**
 * Konfigurierbare Projekt-Links im Studio-Footer ("Weitere Projekte").
 * Sobald deine Rasur-App ihre Ziel-URL auf der VPS hat, einfach den
 * auskommentierten Eintrag unten aktivieren und Namen/URL anpassen.
 */
export const RELATED_PROJECTS: RelatedProject[] = [
  // {
  //   title: { de: "Rasur App", en: "Shave App" },
  //   subtitle: {
  //     de: "Weiteres Projekt — bald direkt auf dieser VPS verlinkt",
  //     en: "Sibling project — hosted on this VPS",
  //   },
  //   url: "https://example.com/rasur",
  //   badge: { de: "Weiteres Projekt", en: "More" },
  // },
  {
    title: { de: "ArcWeave auf GitHub", en: "ArcWeave on GitHub" },
    subtitle: {
      de: "Quellcode, Schemas, Releases & CLI (MIT OR Apache-2.0)",
      en: "Source code, schemas, releases & CLI (MIT OR Apache-2.0)",
    },
    url: "https://github.com/Hainlein4711/ArcWeave",
    badge: { de: "Open Source", en: "Open Source" },
  },
  {
    title: { de: "SolidCraft Plugins", en: "SolidCraft Plugins" },
    subtitle: {
      de: "Direkte CAD-Integration (.sc) über WASM-Komponenten",
      en: "Direct CAD integration (.sc) via WASM components",
    },
    url: "https://github.com/Hainlein4711/ArcWeave/blob/main/docs/SOLIDCRAFT-ANLEITUNG.md",
    badge: { de: "CAD", en: "CAD" },
  },
];
