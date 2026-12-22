import { createFileRoute } from "@tanstack/react-router";
import { LegalPage, type LegalSection } from "@liteforge/ui/components/legal-page";
import { buildOgMeta } from "../lib/og";

const PRIVACY_SECTIONS: LegalSection[] = [
  {
    id: "overview",
    title: "Our Privacy Approach",
    paragraphs: [
      "LiteForge is an independent, ad-free World of Warcraft utility. We do not run third-party advertising networks, sell personal information, or build cross-site tracking profiles.",
      "This Privacy Policy explains what information LiteForge collects, how we use it, and the controls you have over your data.",
    ],
  },
  {
    id: "data-we-collect",
    title: "Information We Collect",
    paragraphs: [
      "We only collect data needed to power the features you choose to use:",
    ],
    bullets: [
      "Authentication: Battle.net OAuth account ID and BattleTag (we strip numeric discriminators from all public pages) and, if you choose to link Discord, your Discord user ID and username.",
      "Character & Guild Data: WoW characters, realms, levels, equipped gear, talents, reputations, PvP standing, professions, and guild memberships synced via Battle.net or LiteForge Companion.",
      "Crowdsourced Game Data: Combat Logs, Auction House snapshots, Codex item/quest/NPC/spell observations, and Loot Council award records uploaded by you or your desktop app.",
      "User Content: Community guides, comments, raid signups, Soft Reserves, boss assignments, addon/leveling packs, and UI/macro strings you create.",
      "Cloud WTF Backups: If you opt into cloud backups, your archived WTF configuration files along with basic machine metadata (hostname/OS label) you attach for identification.",
      "Operational Logs: Standard server request metadata (such as IP address, timestamp, and user-agent) used strictly for security, rate limiting, and debugging.",
    ],
  },
  {
    id: "how-we-use",
    title: "How We Use Information",
    paragraphs: [
      "We use collected data solely to operate and improve LiteForge:",
    ],
    bullets: [
      "Render public and private Armory profiles, guild hubs, raid planners, and parse rankings.",
      "Deduplicate and aggregate crowdsourced Codex entries, Auction House price histories, and Combat Log reports.",
      "Deliver raid signup updates to your linked Discord server webhooks or bot interactions.",
      "Maintain session security, prevent abuse, and diagnose service errors.",
    ],
  },
  {
    id: "public-vs-private",
    title: "Public vs. Private Data",
    paragraphs: [
      "Character Armory links, public Combat Logs, guild kill rankings, public PUG raids, Codex entries, and published community guides or packs are publicly visible so players can share and collaborate.",
      "Cloud WTF backups, private guides, private/paid creator group content, and OAuth tokens are restricted to authorized accounts and never exposed publicly.",
    ],
  },
  {
    id: "cookies-storage",
    title: "Cookies & Local Storage",
    paragraphs: [
      "LiteForge uses strictly necessary session cookies and local browser storage to keep you signed in, remember your active WoW flavor, and save UI preferences (such as Grid/List view mode on the Addon Directory).",
      "We do not use third-party advertising cookies or cross-site analytics trackers.",
    ],
  },
  {
    id: "third-parties",
    title: "Infrastructure & Service Providers",
    paragraphs: [
      "LiteForge runs on Fly.io (hosting, compute, and persistent volume storage) and interacts with Battle.net OAuth, Discord OAuth/Interactions, GitHub (source hosting & desktop releases), and upstream addon APIs when you invoke features that depend on them.",
      "We do not sell, rent, or trade your personal data to data brokers or marketers.",
    ],
  },
  {
    id: "retention-deletion",
    title: "Data Retention & Deletion",
    paragraphs: [
      "You can unlink your Discord account, remove raid signups or LFG listings, and delete your cloud WTF backups directly in the app. For full account or data deletion requests, open an issue on our GitHub repository.",
      "Aggregated, anonymized statistical data (such as item drop rates or historical AH price candles) may be retained after individual records are removed.",
    ],
  },
  {
    id: "children",
    title: "Children's Privacy",
    paragraphs: [
      "LiteForge is not directed at children under 13 (or the minimum age required by your jurisdiction), and we do not knowingly collect personal information from children.",
    ],
  },
  {
    id: "changes",
    title: "Changes to This Policy",
    paragraphs: [
      "We may update this Privacy Policy as features change. The \"Updated\" date at the top of this page reflects the most recent revision.",
    ],
  },
];

export const Route = createFileRoute("/privacy")({
  head: () =>
    buildOgMeta({
      title: "Privacy Policy — LiteForge",
      description:
        "How LiteForge handles Battle.net & Discord authentication, Armory data, crowdsourced logs, cloud WTF backups, and cookies. No ads, no data selling.",
      siteName: "LiteForge Legal",
      badge: "PRIVACY POLICY",
      subtitle: "Ad-Free, Privacy-First Community Platform",
      lines: [
        "No ad networks, no cross-site tracking, no data brokers",
        "Private cloud WTF backups & stripped BattleTag discriminators",
      ],
    }),
  component: () => (
    <LegalPage
      kicker="LiteForge Legal"
      title="Privacy Policy"
      subtitle="LiteForge is built without ads or data brokers. Here is exactly what we collect to run the site, desktop app, and Companion addons—and how we protect it."
      lastUpdated="December 21, 2026"
      activeDoc="privacy"
      sections={PRIVACY_SECTIONS}
      attribution="Adapted from open-source community Privacy Policy templates (CC BY-SA 4.0) and tailored for LiteForge."
    />
  ),
});
