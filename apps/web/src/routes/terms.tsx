import { createFileRoute } from "@tanstack/react-router";
import { LegalPage, type LegalSection } from "@liteforge/ui/components/legal-page";
import { buildOgMeta } from "../lib/og";

const TERMS_SECTIONS: LegalSection[] = [
  {
    id: "acceptance",
    title: "Acceptance of Terms",
    paragraphs: [
      "Welcome to LiteForge. By accessing or using the LiteForge website, desktop application, Companion addon suite, Discord integration, or APIs (collectively, the \"Service\"), you agree to be bound by these Terms of Service.",
      "If you do not agree with these terms, please discontinue use of the Service. We may update these terms as LiteForge evolves; continued use after changes are posted constitutes acceptance of the revised terms.",
    ],
  },
  {
    id: "unofficial",
    title: "Unofficial Fan Project & Trademarks",
    paragraphs: [
      "LiteForge is an independent, open-source community tool and is not affiliated with, endorsed by, sponsored by, or specifically approved by Blizzard Entertainment, Inc., Discord Inc., CurseForge, or any third-party game or platform publisher.",
      "World of Warcraft, Battle.net, and related names, logos, and assets are trademarks or registered trademarks of Blizzard Entertainment, Inc. in the United States and other countries.",
    ],
  },
  {
    id: "accounts",
    title: "Accounts & Third-Party Authentication",
    paragraphs: [
      "Certain features (such as syncing Armory characters, uploading Combat Logs, managing Guilds and Raid Events, publishing Guides or Packs, and storing cloud WTF backups) require signing in with Battle.net OAuth and optionally linking a Discord account.",
      "You are responsible for activity performed through your authenticated session. You may disconnect Battle.net or Discord access at any time through your account settings on those respective platforms.",
    ],
  },
  {
    id: "user-content",
    title: "User-Submitted & Crowdsourced Data",
    paragraphs: [
      "LiteForge relies on community contributions, including Combat Log uploads, Auction House snapshots, Codex observations captured by LiteForge Companion, Armory character snapshots, Loot Council awards, community guides, comments, and addon/leveling packs.",
      "By submitting content or enabling automated uploads, you confirm you have the right to share that data and grant LiteForge a worldwide, non-exclusive, royalty-free license to store, index, display, aggregate, and serve it as part of the Service. You retain ownership of your original authored guides and packs.",
    ],
  },
  {
    id: "acceptable-use",
    title: "Acceptable Use",
    paragraphs: [
      "You agree to use LiteForge responsibly and in compliance with applicable laws and game Terms of Service. You agree not to:",
    ],
    bullets: [
      "Upload fabricated, corrupted, malicious, or deliberately misleading Combat Logs, market scans, or Codex observations.",
      "Abuse, scrape excessively, probe, or attempt to disrupt LiteForge servers, APIs, or other users' sessions.",
      "Post unlawful, harassing, hateful, or infringing content in guides, guild descriptions, comments, or packs.",
      "Bypass access controls, private guild visibility, creator group permissions, or review queues.",
    ],
  },
  {
    id: "addons-backups",
    title: "Addons, Desktop App & Cloud Backups",
    paragraphs: [
      "LiteForge distributes and mirrors community addons and provides optional cloud backup storage for World of Warcraft WTF configuration files. Always review addons you install and keep local copies of critical configuration files.",
      "Addon authors retain rights to their respective addons under their chosen licenses.",
    ],
  },
  {
    id: "disclaimers",
    title: "Disclaimer of Warranties & Limitation of Liability",
    paragraphs: [
      "The Service is provided on an \"AS IS\" and \"AS AVAILABLE\" basis without warranties of any kind, whether express or implied, including merchantability, fitness for a particular purpose, accuracy of game data or market prices, or uninterrupted availability.",
      "To the maximum extent permitted by law, LiteForge and its contributors shall not be liable for any indirect, incidental, special, consequential, or punitive damages, or any loss of data, in-game items, accounts, or profits arising from your use of the Service.",
    ],
  },
  {
    id: "termination",
    title: "Suspension & Termination",
    paragraphs: [
      "We reserve the right to suspend or remove access, revoke API sessions, or delete content that violates these terms or harms the Service or community.",
    ],
  },
  {
    id: "contact",
    title: "Contact & Open Source",
    paragraphs: [
      "Questions, takedown requests, or legal inquiries can be submitted via our public GitHub repository issues page.",
    ],
  },
];

export const Route = createFileRoute("/terms")({
  head: () =>
    buildOgMeta({
      title: "Terms of Service — LiteForge",
      description:
        "Terms of Service governing the LiteForge website, desktop app, Companion addon suite, Discord integration, and APIs.",
      siteName: "LiteForge Legal",
      badge: "TERMS OF SERVICE",
      subtitle: "LiteForge Website, Desktop App & Companion Suite",
      lines: [
        "Open-source, ad-free community platform",
        "Battle.net & Discord OAuth guidelines",
      ],
    }),
  component: () => (
    <LegalPage
      kicker="LiteForge Legal"
      title="Terms of Service"
      subtitle="Clear, plain-English rules for using the LiteForge website, desktop app, Companion addon suite, Discord bot, and open APIs."
      lastUpdated="December 21, 2026"
      activeDoc="terms"
      sections={TERMS_SECTIONS}
      attribution="Adapted from open-source community Terms of Service templates (CC BY-SA 4.0) and tailored for LiteForge."
    />
  ),
});
