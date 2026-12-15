/// <reference types="vite/client" />
/// <reference types="svelte" />

interface ImportMetaEnv {
  readonly VITE_TRANSPORT?: 'mock' | 'http';
  readonly VITE_PROTOTYPE?: string;
}
