/// <reference types="vite/client" />
/// <reference types="svelte" />

interface ImportMetaEnv {
  readonly VITE_TRANSPORT?: 'mock' | 'http' | 'tauri';
  readonly VITE_PROTOTYPE?: string;
}
