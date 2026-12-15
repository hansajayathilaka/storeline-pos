Storeline - run notes (prototype build)
=======================================

This archive holds:

  sl-server   the Storeline server: HTTP API plus the built-in screens
  sl-cli      database maintenance (seed, check, backup, migrate)
  LICENSE

Start the server
----------------
  Linux:    ./sl-server
  Windows:  .\sl-server.exe

Then open http://127.0.0.1:8787 in a browser. The first start asks you to
create the owner account.

Where the data goes
-------------------
  Windows:  %ProgramData%\Storeline\   (shop.db, logs\)
  Linux:    ./Storeline/ in the current folder (no %ProgramData%); use --data-dir.
  Use --data-dir <folder> to choose another place.

Useful options
--------------
  sl-server --help
  sl-server --version
  sl-server --data-dir <folder> --bind 127.0.0.1:8787

Check a database
----------------
  sl-cli check --db <folder>/shop.db

Notes
-----
  * The screens in this build use the built-in sample data (mock transport);
    they do not yet read the server database. This is a prototype.
  * The server listens on this PC only (127.0.0.1). LAN mode and TLS come later.
  * Keep a copy of the data folder before trying new versions.
