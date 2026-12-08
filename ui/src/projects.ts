import type { Lang } from "./i18n";

export interface RelatedProject {
  title: Record<Lang, string>;
  subtitle: Record<Lang, string>;
  url: string;
  badge?: Record<Lang, string>;
}

/**
 * Configurable cross-project links in the Studio footer ("More Projects").
 * Uncomment and customize the entry below to link your own sibling app or site.
 */
export const RELATED_PROJECTS: RelatedProject[] = [
  // {
  //   title: { de: "Mein weiteres Projekt", en: "My Other Project" },
  //   subtitle: {
  //     de: "Eigenes Nebenprojekt — z. B. auf derselben Domain gehostet",
  //     en: "Custom sibling project — e.g. hosted on the same domain",
  //   },
  //   url: "https://example.com/my-project",
  //   badge: { de: "Projekt", en: "Project" },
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
  {
    title: { de: "Buy me a coffee", en: "Buy me a coffee" },
    subtitle: {
      de: "Entwicklung von ArcWeave freiwillig unterstützen (externer Link)",
      en: "Optionally support ArcWeave development (external link)",
    },
    url: "https://www.buymeacoffee.com/spookyger0",
    badge: { de: "Support", en: "Support" },
  },
];
