// Stops the server started by global-setup, keeps its log and removes the temporary database.
// Set E2E_KEEP_DATA=1 to keep the database for inspection.
import { cpSync, existsSync, readFileSync, rmSync } from 'node:fs';
import { DATA_DIR, PID_FILE, SERVER_LOGS } from './config';
import { killServer } from './server';

export default async function globalTeardown(): Promise<void> {
  if (existsSync(PID_FILE)) {
    killServer(Number(readFileSync(PID_FILE, 'utf8')));
    rmSync(PID_FILE, { force: true });
    // Give the server a moment to flush its log before it is copied out.
    await new Promise((resolve) => setTimeout(resolve, 300));
  }
  // sl-host writes its daily log file to <data dir>/logs/ (server.log.<date>): keep it for the report.
  if (existsSync(`${DATA_DIR}/logs`)) cpSync(`${DATA_DIR}/logs`, SERVER_LOGS, { recursive: true });
  if (process.env.E2E_KEEP_DATA !== '1') rmSync(DATA_DIR, { recursive: true, force: true });
}
