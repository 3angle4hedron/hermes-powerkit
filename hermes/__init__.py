"""Powerkit Hermes plugin.

The agent-side surface is the dashboard tab + backend routes in
dashboard/plugin_api.py; the desktop half is desktop/plugin.js. No Python tools
are registered here, so register() is intentionally a no-op.
"""


def register(ctx):
    return None
