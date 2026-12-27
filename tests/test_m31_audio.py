"""Bounded file preview and safety checks. No audio devices or board."""
import unittest
import threading
from types import SimpleNamespace
from live.engine import Engine,FileClock
from hardware.session import Session


class PreviewTests(unittest.TestCase):
    def create(self,frames=32,depth=3,clip=b'abcd'):
        engine=Engine(None,frames,frames*16,frames*depth,adaptive=True)
        file=FileClock(engine,clip)
        for _ in range(depth):
            self.assertTrue(file.submit())
        self.assertFalse(file.submit())
        return engine,file

    def exchange(self,e):
        block=bytearray(4*e.frames)
        self.assertTrue(e.input.take(block))
        self.assertTrue(e.output.put(block))
        return bytes(block)

    def test_short_clip_and_cursor_integrity(self):
        for n in [1,3,7,31,32,37,63,193]:
            src=bytes((v*i)%255 for i in range(n)for v in [1,2,3,4])
            e,p=self.create(clip=src)
            stream=b''
            for i in range(3):
                stream+=self.exchange(e)
            for j in range(100):
                p.step()
                stream+=self.exchange(e)
                self.assertEqual(p.cursor,32*(j+1)%n)
                self.assertEqual(e.input.written-e.played,e.prebuffer)
                self.assertFalse(any(p.discard))
            self.assertEqual(stream,(src*(1+len(stream)//len(src)))[:len(stream)])
            self.assertEqual(p.missed,0)

    def test_starvation_refill_is_visible_and_bounded(self):
        e,p=self.create()
        for _ in range(3):self.exchange(e)
        for _ in range(3):p.step()
        p.step()
        self.assertTrue(p.resuming)
        held=e.input.written
        self.assertEqual(e.underruns,1)
        self.assertEqual(e.target,e.prebuffer)
        self.exchange(e)
        p.step()
        self.assertEqual(e.input.written,held)
        self.assertEqual(e.overruns,0)
        self.exchange(e);self.exchange(e)
        p.step(p.period*2.5)
        self.assertEqual(p.missed,4*e.frames)
        self.assertEqual(p.late,2)
        self.assertEqual(p.recoveries,1)
        self.assertEqual(e.silences,2)
        self.assertEqual(p.telemetry()['preview_rate_x'],.5)

    def test_late_presentation_does_not_count_as_worker_loss(self):
        e,p=self.create(depth=1)
        self.exchange(e);p.step(p.period*1.15)
        self.assertEqual(p.late,1)
        self.assertEqual(e.underruns,0)
        self.assertEqual(p.missed,e.frames)

    def test_pause_and_stop_before_ever_arming(self):
        e=Engine(None,64,128,128);p=FileClock(e,b'1234')
        paused=threading.Event()
        def pause():
            paused.set();return True
        t=threading.Thread(target=p.run,args=(e.stop_flag,pause),daemon=True)
        t.start()
        self.assertTrue(paused.wait(2))
        e.stop()
        t.join(2)
        self.assertFalse(t.is_alive())
        self.assertEqual(e.input.used,0)
        self.assertEqual(p.missed,0)

    def test_invalid_source_and_mode(self):
        e=Engine(None)
        for src in [b'',b'partial',b'1']:
            with self.assertRaises(ValueError):FileClock(e,src)
        e.muted=False
        with self.assertRaises(ValueError):FileClock(e,b'1234')
        for kwargs in [dict(profile=True),dict(serial_probe=True)]:
            session=Session('.',None,'example',**kwargs)
            with self.assertRaises(ValueError):session.audio_direct(True)

    def test_device_disappears_during_status(self):
        from live.controller import Controller
        class Missing:
            @property
            def active(self):
                raise OSError("Endpoint removed")
        app=Controller('.',None)
        app.stream=Missing()
        app.launch_s=app.boot_s=0
        app.session=SimpleNamespace(proc=SimpleNamespace(poll=lambda:None),first_output_s=None,now=0)
        app.engine=Engine(SimpleNamespace(session=app.session))
        app.engine.muted=False
        self.assertEqual(app.telemetry()['state'],'fault')
        self.assertTrue(app.engine.muted)
        with self.assertRaises(ValueError):app.mute(False)

    def test_no_control_reordering_after_recovery(self):
        committed=[]
        ready=threading.Event()
        def reply(pcm):
            ready.set()
            return bytes(pcm)
        r=SimpleNamespace(exchange=reply,outputs=lambda:None,
                          schedule=lambda *args:committed.append(args))
        e=Engine(r,32,128,64)
        e.set('knob',.25);e.set('encoder',2);e.set('switch',True)
        e.start()
        try:
            file=FileClock(e,b'1234')
            file.submit();file.submit()
            self.assertTrue(ready.wait(2))
            self.assertEqual(committed,[('knob',.25),('encoder',2),('switch',True)])
        finally:e.stop()
