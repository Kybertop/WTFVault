export function formatBytes(bytes: number | null | undefined): string {
  if (bytes == null || Number.isNaN(bytes)) return "--";
  if (bytes < 1024) return bytes + " B";
  const units = ["KB", "MB", "GB", "TB"];
  let val = bytes / 1024;
  let idx = 0;
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024;
    idx++;
  }
  return val.toFixed(val >= 100 ? 0 : 1) + " " + units[idx];
}

export function formatTimestamp(iso: string | null | undefined): string {
  if (!iso) return "Never";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleString(undefined, {
    year: "numeric",
    month: "short",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function formatUnixUtc(sec: number | null | undefined): string {
  if (!sec) return "--";
  return formatTimestamp(new Date(sec * 1000).toISOString());
}

const CLASS_COLORS: Record<string, string> = {
  DEATHKNIGHT: "#C41E3A",
  DEMONHUNTER: "#A330C9",
  DRUID: "#FF7C0A",
  EVOKER: "#33937F",
  HUNTER: "#AAD372",
  MAGE: "#3FC7EB",
  MONK: "#00FF98",
  PALADIN: "#F48CBA",
  PRIEST: "#FFFFFF",
  ROGUE: "#FFF468",
  SHAMAN: "#0070DD",
  WARLOCK: "#8788EE",
  WARRIOR: "#C69B6D",
};

export function classColor(classFile: string | null | undefined): string {
  if (!classFile) return "#5B8DEF";
  return CLASS_COLORS[classFile.toUpperCase()] ?? "#5B8DEF";
}

export function formatGold(copper: number | null | undefined): string {
  if (copper == null || Number.isNaN(copper)) return "--";
  const totalCopper = Math.max(0, Math.floor(copper));
  const gold = Math.floor(totalCopper / 10000);
  const silver = Math.floor((totalCopper % 10000) / 100);
  if (gold >= 100) {
    return gold.toLocaleString("en-US") + "g";
  }
  if (gold > 0) {
    return silver > 0 ? gold + "g " + silver + "s" : gold + "g";
  }
  return silver + "s";
}
