import type { Firestore } from 'firebase/firestore';

/** Public web config for the prototype Firebase project (safe to ship in the browser bundle). */
export const firebaseConfig = {
  apiKey: 'AIzaSyBbZKxh1DRzg9H-m-vxXHQ1mpVFAI_zjjQ',
  authDomain: 'inventory-management-44d6c.firebaseapp.com',
  projectId: 'inventory-management-44d6c',
  storageBucket: 'inventory-management-44d6c.firebasestorage.app',
  messagingSenderId: '113326789169',
  appId: '1:113326789169:web:8a4bf75c73470ad5cbbb10',
  measurementId: 'G-7QZSFMCV58',
} as const;

let dbPromise: Promise<Firestore> | null = null;

/**
 * Lazily initialise Firebase and return the Firestore instance.
 * The heavy SDKs are loaded on demand so they stay out of the initial chunk.
 */
export async function getDb(): Promise<Firestore> {
  // Tests must never touch the live project.
  if (import.meta.env.MODE === 'test') {
    throw new Error('Firebase is disabled while running tests');
  }
  dbPromise ??= (async () => {
    const [{ initializeApp, getApps, getApp }, { getFirestore }] = await Promise.all([
      import('firebase/app'),
      import('firebase/firestore'),
    ]);
    const app = getApps().length > 0 ? getApp() : initializeApp(firebaseConfig);
    return getFirestore(app);
  })();
  return dbPromise;
}
