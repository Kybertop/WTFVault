export const mediaKey = "wtfvault.media.v1";
export const defaults = {
  enabled:false, x:0.98, y:0.12, hover:false, companion:false, locked:true,
  opacity:92, artwork:true, classic:false
};
export type Settings = typeof defaults;
export type Track = {
  app:string; title:string; artist:string; playing:boolean; next:boolean;
  previous:boolean; toggle:boolean; cover:string|null;
};
export function settings(): Settings {
  try { return {...defaults, ...JSON.parse(localStorage.getItem(mediaKey) || "{}")}; }
  catch { return {...defaults}; }
}
export function save(value: Settings) {
  localStorage.setItem(mediaKey, JSON.stringify(value));
}
