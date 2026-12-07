const STORAGE_KEY = "fluxtun_snowfall";
const SNOWFALL_EVENT = "fluxtun:snowfall";

export function readSnowfall(): boolean {
  try {
    return localStorage.getItem(STORAGE_KEY) === "1";
  } catch {
    return false;
  }
}

export function writeSnowfall(value: boolean) {
  try {
    localStorage.setItem(STORAGE_KEY, value ? "1" : "0");
  } catch {
    return;
  }
  window.dispatchEvent(new Event(SNOWFALL_EVENT));
}

export function subscribeSnowfall(listener: () => void): () => void {
  const sync = () => listener();
  window.addEventListener("storage", sync);
  window.addEventListener(SNOWFALL_EVENT, sync);
  return () => {
    window.removeEventListener("storage", sync);
    window.removeEventListener(SNOWFALL_EVENT, sync);
  };
}
