export interface RelatedProject {
  title: string;
  subtitle: string;
  url: string;
  badge?: string;
}

/**
 * Konfigurierbare Projekt-Links im Studio-Footer ("Weitere Projekte").
 * Sobald deine Rasur-App ihre Ziel-URL auf der VPS hat, einfach den
 * auskommentierten Eintrag unten aktivieren und Namen/URL anpassen.
 */
export const RELATED_PROJECTS: RelatedProject[] = [
  // {
  //   title: "Rasur App",
  //   subtitle: "Weiteres Projekt — bald direkt auf dieser VPS verlinkt",
  //   url: "https://example.com/rasur",
  //   badge: "Weiteres Projekt",
  // },
  {
    title: "ArcWeave auf GitHub",
    subtitle: "Quellcode, Schemas, Releases & CLI (MIT OR Apache-2.0)",
    url: "https://github.com/Hainlein4711/ArcWeave",
    badge: "Open Source",
  },
  {
    title: "SolidCraft Plugins",
    subtitle: "Direkte CAD-Integration (.sc) über WASM-Komponenten",
    url: "https://github.com/Hainlein4711/ArcWeave/blob/main/docs/SOLIDCRAFT-ANLEITUNG.md",
    badge: "CAD",
  },
];
