import asyncio, json, time, sys
import numpy as np, soundfile as sf, websockets

async def main():
    wav = sys.argv[1]
    port = int(sys.argv[2]) if len(sys.argv) > 2 else 8092
    audio, sr = sf.read(wav, dtype="float32")
    if audio.ndim > 1: audio = audio.mean(axis=1)
    pcm = (np.clip(audio, -1, 1) * 32767).astype("<i2").tobytes()
    chunk = 16000 * 80 // 1000 * 2
    async with websockets.connect(f"ws://127.0.0.1:{port}/v1/audio/transcriptions/realtime", max_size=None) as ws:
        t0 = time.perf_counter()
        first = await ws.recv(); print("RECV", round(time.perf_counter()-t0,3), str(first)[:300])
        await ws.send(json.dumps({"type":"session.update","session":{"sample_rate":16000,"automatic_punctuation":True,"endpointing_ms":800}}))
        print("SENT update")
        async def rx():
            try:
                while True:
                    m = await asyncio.wait_for(ws.recv(), timeout=3.0)
                    print("RECV", round(time.perf_counter()-t0,3), str(m)[:400])
            except Exception as e:
                print("RX END", type(e).__name__)
        task = asyncio.create_task(rx())
        for pos in range(0, len(pcm), chunk):
            await ws.send(pcm[pos:pos+chunk]); await asyncio.sleep(0.08)
        await ws.send(np.zeros(16000*2, dtype='<i2').tobytes()); await asyncio.sleep(0.5)
        await ws.send(json.dumps({"type":"input_audio_buffer.commit"}))
        await asyncio.sleep(2.0)
        task.cancel()

asyncio.run(main())
