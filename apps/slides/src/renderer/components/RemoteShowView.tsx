/**
 * Driven show window (?mode=show&slide=n): another app on this computer (DT Show)
 * asked, through the shell's control socket, for this presentation to play in a
 * window the main process placed (main/remote-show.ts). It runs the ordinary
 * SlideShowView, so transitions, animations and media are the same as a show
 * started in the editor, and answers the driver's `show` requests through
 * `window.__genofficeControl` (next / prev / goto / black / unblack / stop / state).
 *
 * The session is shared with the editor tab, so the document loads as the
 * audience window's does. Ending the show (Esc, the end screen, `stop`) closes
 * the window; the driver sees `active: false` and moves on.
 */
import React, { useEffect, useRef, useState } from 'react'
import type { RenderSlide } from '@dtoffice/pptx-render'
import type { ControlReply as RendererControlReply } from '../control'
import { SlideShowView, type ShowRemote } from './SlideShowView'
import { useSlideImages } from './AudienceView'

type ShowRequest = { cmd: string; action?: string; slide?: number }

/** How long a step gets to render before its reply reads the show's position */
const STEP_SETTLE_MS = 50

export function RemoteShowView() {
  const [slides, setSlides] = useState<RenderSlide[] | null>(null)
  const images = useSlideImages(slides)
  const remote = useRef<ShowRemote | null>(null)
  const startAt = useRef(Number(new URLSearchParams(window.location.search).get('slide')) || 0)

  useEffect(() => {
    let stop = false
    const tryLoad = (attempt: number) => {
      void window.slidesApi.getRenderSlides().then((r) => {
        if (stop) return
        if (r && r.length > 0) {
          startAt.current = Math.min(Math.max(0, startAt.current), r.length - 1)
          setSlides(r)
        } else if (attempt < 20) window.setTimeout(() => tryLoad(attempt + 1), 250)
      })
    }
    tryLoad(0)
    return () => {
      stop = true
    }
  }, [])

  useEffect(() => {
    const handler = (req: ShowRequest): RendererControlReply => {
      const show = remote.current
      if (req.cmd !== 'show') {
        return {
          status: 'error',
          error: { reason: 'unsupported', message: 'a show window only answers show requests' },
        }
      }
      if (!show) return { status: 'not_ready' }
      switch (req.action) {
        case 'next':
          show.next()
          break
        case 'prev':
          show.prev()
          break
        case 'goto':
          if (req.slide !== undefined) show.goto(req.slide)
          break
        case 'black':
          show.setScreen('black')
          break
        case 'unblack':
          show.setScreen('none')
          break
        case 'stop':
          // answer first: closing the window drops the reply's channel
          window.setTimeout(() => show.stop(), 0)
          return { status: 'ok', result: { active: false } }
      }
      return { status: 'ok', result: { active: true, ...show.state() } }
    }
    ;(window as unknown as Record<string, unknown>).__genofficeControl = (req: ShowRequest) =>
      new Promise<RendererControlReply>((resolve) => {
        const reply = handler(req)
        if (reply.status !== 'ok' || req.action === 'stop' || req.action === 'state') {
          resolve(reply)
          return
        }
        // let React commit the step (and re-fill `remote`), then report where the show is;
        // a zero timeout can run before the commit and answer with the previous slide
        window.setTimeout(() => {
          const show = remote.current
          resolve(show ? { status: 'ok', result: { active: true, ...show.state() } } : reply)
        }, STEP_SETTLE_MS)
      })
    return () => {
      delete (window as unknown as Record<string, unknown>).__genofficeControl
    }
  }, [])

  if (!slides) return <div className="slideshow" />
  return (
    <SlideShowView
      slides={slides}
      images={images}
      startAt={startAt.current}
      placed
      remote={remote}
      onExit={() => window.close()}
    />
  )
}
