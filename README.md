# cdf (change directory favorites)

A tiny CLI tool for Windows that lets you `cd` to your favorite directories interactively.

## Usage

```
cdf             # Arrow-key picker — select a favorite, shell cds there
cdf --manage    # Windows GUI to add, remove, and reorder favorites
```

Favorites are stored in `%APPDATA%\cdf\favorites.json`.

## Requirements

- Windows
- [Node.js](https://nodejs.org) (v18+)

## Installation

```powershell
git clone <repo-url>
cd cdf
.\install.ps1
```

Then restart your terminal (or run `. $PROFILE`).

To uninstall:

```powershell
.\install.ps1 -Uninstall
```
