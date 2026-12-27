from fastapi import FastAPI
import asyncio

app = FastAPI()

@app.get("/hello")
async def hello():
    return {"ok": True}

@app.get("/slow")
async def slow():
    await asyncio.sleep(0.1)
    return {"ok": True}
