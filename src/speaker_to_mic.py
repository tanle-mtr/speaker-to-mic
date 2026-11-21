#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
speaker_to_mic.py —— 把系统默认扬声器正在播放的声音，经 VB-Cable 转发为一个
虚拟麦克风输入（其他软件在麦克风列表里选 "CABLE Output" 即可听到系统声）。

无界面、后台常驻、异常自动重连、单实例运行。一般无需任何参数，全部自动匹配。

设计要点（针对实际踩坑）：
  * 不依赖设备索引：Windows 音频设备枚举顺序会随驱动/设备变动，旧索引会指到
    别的设备，导致"进程活着但在静默转发"。这里按【默认输出设备名】匹配回环。
  * 每 30 秒校验默认输出是否变化，变化立即重建流。
  * 单实例：Windows 命名互斥，避免计划任务与手动启动同时运行造成双重写入（断续失真）。
  * 写端 blocksize 与采集块对齐，减少长期运行时的缓冲堆积。

可选参数：
    --gain 1.0          音量增益(默认1.0)
    --source "设备名"   指定要采集的播放设备，默认跟随系统默认输出
    --cable "VB-Audio"  虚拟声卡写入端名称关键字
日志：脚本所在目录 speaker_to_mic.log
依赖：pyaudiowpatch, sounddevice, numpy
"""
import argparse
import os
import sys
import time
import ctypes
import traceback
from datetime import datetime

import numpy as np
import sounddevice as sd
import pyaudiowpatch as pyaudio


def _app_dir() -> str:
    if getattr(sys, "frozen", False):
        return os.path.dirname(sys.executable)
    return os.path.dirname(os.path.abspath(__file__))


LOG_PATH = os.path.join(_app_dir(), "speaker_to_mic.log")
MUTEX_NAME = "Local\\SpeakerToMic_SingleInstance_v2"


def _boost_audio_timing() -> None:
    """把系统定时器精度提到 1ms，并提升当前线程优先级，减少调度抖动导致的断续。"""
    try:
        ctypes.windll.winmm.timeBeginPeriod(1)
    except Exception:
        pass
    try:
        # THREAD_PRIORITY_TIME_CRITICAL = 15
        ctypes.windll.kernel32.SetThreadPriority(
            ctypes.windll.kernel32.GetCurrentThread(), 15)
    except Exception:
        pass


def log(msg: str) -> None:
    line = "[%s] %s" % (datetime.now().strftime("%Y-%m-%d %H:%M:%S"), msg)
    try:
        with open(LOG_PATH, "a", encoding="utf-8") as f:
            f.write(line + "\n")
    except Exception:
        pass


def acquire_single_instance():
    """命名互斥保证只有一个实例；已有实例时返回 None。"""
    try:
        import ctypes
        from ctypes import wintypes
        kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
        kernel32.CreateMutexW.restype = wintypes.HANDLE
        kernel32.CreateMutexW.argtypes = [ctypes.c_void_p, wintypes.BOOL, wintypes.LPCWSTR]
        h = kernel32.CreateMutexW(None, False, MUTEX_NAME)
        err = ctypes.get_last_error()
        if err == 183:  # ERROR_ALREADY_EXISTS
            return None
        return h
    except Exception:
        return True


def default_output_name():
    try:
        return sd.query_devices(kind="output")["name"]
    except Exception:
        return None


def _hostapi_name(idx: int) -> str:
    return sd.query_hostapis(sd.query_devices()[idx]["hostapi"])["name"]


def find_cable_render(keyword: str = "VB-Audio"):
    """找虚拟声卡写入端（渲染端点），优先 WASAPI，排除 CABLE Output 捕获端。"""
    order = ["Windows WASAPI", "MME", "Windows DirectSound"]
    devs = sd.query_devices()
    for api in order:
        for idx, d in enumerate(devs):
            n = d["name"]
            if (keyword.lower() in n.lower() and d["max_output_channels"] > 0
                    and "cable output" not in n.lower()):
                if _hostapi_name(idx) == api:
                    return idx, n
    return None, None


def pick_loopback(pya: pyaudio.PyAudio, source):
    """返回 (index, rate, channels, name)。优先按设备名匹配，索引仅兜底。"""
    if source:
        for i in range(pya.get_device_count()):
            d = pya.get_device_info_by_index(i)
            if d.get("isLoopbackDevice") and source.lower() in d["name"].lower():
                return i, int(d["defaultSampleRate"]), d["maxInputChannels"], d["name"]
        return None, None, None, None

    # 1) 按系统默认输出设备名，找同名回环（名字稳定，不受枚举顺序影响）
    want = default_output_name()
    if want:
        best = None
        for i in range(pya.get_device_count()):
            d = pya.get_device_info_by_index(i)
            if not d.get("isLoopbackDevice"):
                continue
            if int(d["maxInputChannels"]) <= 0:
                continue
            n = d["name"]
            base = n.replace(" [Loopback]", "")
            if base == want:
                best = d
                break
            if best is None and want.lower() in n.lower():
                best = d
        if best is not None:
            return (best["index"], int(best["defaultSampleRate"]),
                    int(best["maxInputChannels"]), best["name"])

    # 2) 交给库的默认回环
    try:
        lb = pya.get_default_wasapi_loopback()
        if lb:
            return lb["index"], int(lb["defaultSampleRate"]), lb["maxInputChannels"], lb["name"]
    except Exception:
        pass
    return None, None, None, None


def forward_once(args) -> None:
    pya = pyaudio.PyAudio()
    lb_idx, sr, ch, lb_name = pick_loopback(pya, args.source)
    if lb_idx is None:
        raise RuntimeError("找不到可采集的播放设备回环: %s" % args.source)

    cable_idx, cable_name = find_cable_render(args.cable)
    if cable_idx is None:
        raise RuntimeError("未检测到虚拟声卡写入端，请先安装 VB-Cable")

    log("采集 loopback#%d %s @%dHz/%dch -> 虚拟声卡 #%d %s"
        % (lb_idx, lb_name, sr, ch, cable_idx, cable_name))

    stream = pya.open(
        format=pyaudio.paInt16, channels=ch, rate=sr, input=True,
        input_device_index=lb_idx, frames_per_buffer=4096,
    )

    import threading
    from collections import deque
    stop = threading.Event()
    CHUNK = 1024
    bufq = deque(maxlen=24)  # 缓冲上限约 500ms，按帧取用，不再整块丢弃
    state = {"last_rx": time.time(), "cb": 0, "fs": 0, "under": 0, "maxq": 0, "err": None}

    def out_cb(outdata, frames, ti, status):
        # 由声卡时钟回调供数；按帧精确供给，欠载才补零（避免整块丢弃造成断续）
        try:
            _out_fill(outdata, frames)
        except Exception:
            state["err"] = traceback.format_exc()
            outdata.fill(0)

    def _out_fill(outdata, frames):
        st = state
        st["cb"] += 1
        st["fs"] += frames
        need = frames
        got = []
        total = 0
        while total < need and bufq:
            b = bufq[0]
            take = need - total
            if len(b) <= take:
                got.append(b)
                total += len(b)
                bufq.popleft()
            else:
                got.append(b[:take])
                bufq[0] = b[take:]
                total += take
        if total:
            out = np.concatenate(got) if len(got) > 1 else got[0]
            outdata[:total] = out
        if total < need:
            outdata[total:].fill(0)
            st["under"] += 1
        q = sum(len(x) for x in bufq)
        st["maxq"] = max(st["maxq"], q)
        if q > TARGET_Q + 6 * CHUNK:
            # 积压过多：只丢最旧的少量帧（平滑削峰，保留连续性）
            drop = q - (TARGET_Q + 4 * CHUNK)
            while drop > 0 and bufq:
                b = bufq[0]
                if len(b) <= drop:
                    drop -= len(b)
                    bufq.popleft()
                else:
                    bufq[0] = b[drop:]
                    drop = 0

    out = sd.OutputStream(device=cable_idx, samplerate=sr, channels=2,
                          dtype="float32", blocksize=512, callback=out_cb)

    def _stretch(frames, n_out):
        # 线性插值重采样：吸收采集端与虚拟声卡之间的时钟漂移（避免周期性丢块/顿卡）
        if n_out == len(frames) or n_out <= 1:
            return frames
        idx = np.linspace(0, len(frames) - 1, n_out)
        i0 = np.floor(idx).astype(np.int32)
        i1 = np.minimum(i0 + 1, len(frames) - 1)
        w = (idx - i0).reshape(-1, 1).astype(np.float32)
        return frames[i0] * (1.0 - w) + frames[i1] * w

    TARGET_Q = 12 * CHUNK   # 目标水位约 256ms，抗抖动余量更大
    def reader():
        _boost_audio_timing()
        # 阻塞读：采集端缓冲 4096 帧(~85ms)，比轮询更不易溢出丢帧
        while not stop.is_set():
            try:
                raw = stream.read(CHUNK, exception_on_overflow=False)
                frames = np.frombuffer(raw, dtype=np.int16).astype(np.float32) / 32768.0
                if ch == 2:
                    frames = frames.reshape(-1, 2)
                else:
                    frames = np.repeat(frames.reshape(-1, 1), 2, axis=1)
                frames = frames * args.gain
                # 水位调节：积压高于目标就轻度压缩，低于目标就轻度拉伸（幅度上限 ±1.5%，音高变化不可闻）
                q = sum(len(x) for x in bufq)
                ratio = 1.0 - (q - TARGET_Q) / float(TARGET_Q) * 0.4
                ratio = max(0.985, min(1.015, ratio))
                n_out = int(round(CHUNK * ratio))
                bufq.append(_stretch(frames, n_out) if n_out != CHUNK else frames)
                state["last_rx"] = time.time()
            except Exception:
                # 任何异常都不让采集线程死掉：记录原因后继续
                state["err"] = traceback.format_exc()
                time.sleep(0.02)

    tr = threading.Thread(target=reader, daemon=True)
    tr.start()

    # 预填充：等缓冲攒到约 170ms 再起播，避免输出端一开始就欠载（断续）
    t_w = time.time()
    while sum(len(x) for x in bufq) < 10 * CHUNK and time.time() - t_w < 2.0:
        time.sleep(0.02)
    out.start()

    silent_n = 0
    last_check = time.time()
    last_stat = time.time()
    cur_out = default_output_name()
    try:
        while True:
            now = time.time()
            if now - last_check >= 30:
                last_check = now
                cur = default_output_name()
                if cur != cur_out:
                    log("默认输出已变化 %s -> %s，重建流" % (cur_out, cur))
                    raise RuntimeError("loopback drift: 默认输出切换")
                try:
                    lb2 = pick_loopback(pya, None)
                    if lb2[3] and lb2[3] != lb_name:
                        log("回环设备变化 %s -> %s，重建流" % (lb_name, lb2[3]))
                        raise RuntimeError("loopback drift: 回环设备变化")
                except RuntimeError:
                    raise
                except Exception:
                    pass
            if not tr.is_alive():
                raise RuntimeError("采集线程已退出，重连")
            # WASAPI loopback 在长时间静音后可能停止推送。超过阈值收不到数据就重启采集流。
            if args.silence_restart > 0 and now - state["last_rx"] > args.silence_restart:
                try:
                    stream.stop_stream()
                    stream.start()
                except Exception:
                    raise RuntimeError("采集流重启失败")
                state["last_rx"] = time.time()
                silent_n += 1
                if silent_n % 30 == 1:
                    log("静音期已重启采集流 %d 次（正常保护机制）" % silent_n)
            if now - last_stat >= 30:
                last_stat = now
                st = state
                log("转发统计: 回调%d次 平均块%.0f帧 欠载%d次 峰值积压%.0f帧"
                    % (st["cb"], st["fs"] / max(st["cb"], 1), st["under"], st["maxq"]))
                if st["err"]:
                    log("采集/回调异常(已自动恢复):\n" + st["err"])
                    st["err"] = None
                st["cb"] = st["fs"] = st["under"] = st["maxq"] = 0
            time.sleep(0.5)
    finally:
        stop.set()
        time.sleep(0.2)
        try:
            stream.stop_stream(); stream.close()
        except Exception:
            pass
        try:
            out.stop(); out.close()
        except Exception:
            pass
        try:
            pya.terminate()
        except Exception:
            pass


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--gain", type=float, default=1.0)
    ap.add_argument("--source", default=None)
    ap.add_argument("--cable", default="VB-Audio")
    ap.add_argument("--silence-restart", type=float, default=0.0,
                    help="静音超过该秒数重启采集流（0=关闭，实测静默后 loopback 可自然恢复）")
    args = ap.parse_args()

    h = acquire_single_instance()
    if h is None:
        log("已有实例在运行，本实例退出")
        return

    log("=== speaker_to_mic 启动 ===")
    while True:
        try:
            forward_once(args)
        except Exception:
            log("会话异常，1秒后重连:\n" + traceback.format_exc())
            time.sleep(1)


if __name__ == "__main__":
    main()
