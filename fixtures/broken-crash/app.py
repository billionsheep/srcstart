"""Fail during application setup, before binding a port."""


def configure():
    raise RuntimeError("Missing API key: DEMO_API_KEY")


configure()
