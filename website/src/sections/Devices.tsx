// The same scene appears on both screens to illustrate a mirrored desktop.
function Landscape() {
  return (
    <symbol id="wallpaper" viewBox="0 0 400 240" preserveAspectRatio="xMidYMid slice">
      <defs>
        <linearGradient id="sky" x2="0" y2="1">
          <stop stopColor="#85cdc7" />
          <stop offset=".55" stopColor="#d7ebc7" />
          <stop offset="1" stopColor="#ffe2a0" />
        </linearGradient>
        <linearGradient id="lake" x2="0" y2="1">
          <stop stopColor="#fbe7a2" />
          <stop offset=".32" stopColor="#82cdc0" />
          <stop offset="1" stopColor="#2a9992" />
        </linearGradient>
        <path id="pine" d="M0 0l-3 13 1.7-.6-4.5 11 2.8-1.1-5 10.7 3.4-1L-10 43l8.8-1v5h2.4v-5l8.8 1-5.4-11L8 33 3 22.3l2.8 1.1-4.5-11L3 13z" />
      </defs>
      <path fill="url(#sky)" d="M0 0H400V161H0z" />
      <circle cx="230" cy="98" r="56" fill="#ffe590" opacity=".4" />
      <circle cx="230" cy="98" r="43" fill="#ffb052" />
      <g fill="#fff9db" opacity=".82">
        <path d="M-7 54q15-18 35-12 7-15 24-9 14 4 14 13 8-4 15 1l48 7zM162 69l32-4q10-11 22-7 5 0 11 7l23 4zM265 41l32-4q4-7 14-6 11-19 33-10l13 11q11-3 23 6l20 3z" />
      </g>
      <g stroke="#275d53" strokeWidth="1.5" fill="none" strokeLinecap="round">
        <path d="M140 42q6-2 10 4 1-6 9-7m106 18q5-1 9 4 1-5 7-6m-108-24q3-1 6 2 1-4 5-4" />
      </g>
      <path fill="#e7a873" d="m0 116 49-38 42 12 24-14 43 18 17-3 15 8 17-4 16 12 15-5 44-32 22 11 26-8 70 30v72H0z" />
      <path fill="#9b9f7a" d="m0 101 40-18 22 6 52-32 17 17 8-2 33 31 17-1 24 20 19-4 31-16 25 2 33-29 36-18 43 15v99H0z" />
      <path fill="#fff0c6" d="m67 86 47-29 17 17 8-2 23 22-23-12-7 6-16-19-12 13 3-11-22 16 2-6zM321 75l36-18 39 14-31-4-6 9-7-10z" />
      <path fill="#618e77" d="m0 76 28 7 43 32 21-10 20 3 23-13 45 27 21 3 28 10 28-21 16 1 61-21 15-12 51 1v90H0z" />
      <path fill="#347869" d="m0 87 64 35 35-1 57 17 37 5 29 12 32-16 32-9 36-25 31-2 47-22v90H0z" />
      <path fill="url(#lake)" d="M0 151H400V240H0z" />
      <path d="M161 156h99m-82 9h31m-9 6h31m-46 7h33m14-1h14m-43 9h49m-101 9h34m8 5h23m24-38h18" stroke="#fff1ac" strokeWidth="2" strokeLinecap="round" />
      <path d="M0 110q42-9 80 24l61 11 38 11-66 6L0 166zm400-15-79 32-20 13-45 13 85 7 59-5z" fill="#225c50" />
      <path d="M0 213q57-33 151-18L0 229zm400-24-125-21-39 7 55 7 109 33z" fill="#1c7365" />
      <g fill="#164d43">
        {Array.from({ length: 62 }, (_, i) => {
          const x = i < 31 ? i * 4.7 : 405 - (i - 31) * 4.5
          const d = Math.min(x, 400 - x) / 150
          const h = (1.05 - d * .91) * (.6 + ((i * 27) % 17) / 20)
          return <use key={i} href="#pine" transform={`translate(${x} ${153 - h * 45}) scale(${h})`} />
        })}
      </g>
      <path d="M0 148q46-11 112 26l54 4-40 9-20 1-106 19zm400 1-80 8-53 6 83 9 50 23z" fill="#103f38" />
      <g fill="#0c3835">
        {[[9,2.8],[46,2],[22,2.4],[72,1.3],[94,.88],[108,.67],[391,3.2],[368,2.2],[345,1.62],[322,1.32],[303,.65]].map(([x,h]) =>
          <use key={x} href="#pine" transform={`translate(${x} ${178 - h * 45}) scale(${h})`} />)}
      </g>
      <path d="M0 208q49-24 88-1l28 5 43 28H0zm400-36-42 6-53 21-23 4-58 37h176z" fill="#0c3934" />
      <g fill="#092f2a">
        {[[3,2.3],[40,2.4],[65,1.5],[79,1.3],[112,.6],[382,2.5],[355,1.65],[315,1.15],[336,1],[287,.86],[262,.5]].map(([x,h]) =>
          <use key={x} href="#pine" transform={`translate(${x} ${224 - h * 44}) scale(${h})`} />)}
      </g>
      <path d="M195 193h26l-6 4h-14z" fill="#16483d" />
      <path d="M208 168v23h-13z" fill="#fff2c7" /><path d="M210 175v16h9z" fill="#ed7650"/>
    </symbol>
  )
}

export default function Devices() {
  return (
    <svg className="devices" viewBox="0 0 640 486" role="img" aria-label="An illustration of a phone controlling a PC. Both screens show the same mountain lake.">
      <defs>
        <Landscape />
        <linearGradient id="case" x2=".4" y2="1"><stop stopColor="#fff"/><stop offset="1" stopColor="#dbdfd6"/></linearGradient>
        <linearGradient id="foot" x2=".35" y2="1"><stop stopColor="#89968f"/><stop offset="1" stopColor="#e0e3db"/></linearGradient>
        <pattern width="16" height="16" patternUnits="userSpaceOnUse" id="dot"><circle cx="2" cy="2" r="1" fill="#96b6a1"/></pattern>
        <filter id="soft" x="-30%" y="-100%" width="160%" height="300%"><feGaussianBlur stdDeviation="10"/></filter>
        <clipPath id="large"><rect x="184" y="54" width="416" height="251" rx="7"/></clipPath>
        <clipPath id="small"><rect x="42" y="268" width="334" height="156" rx="19"/></clipPath>
        <path id="mouse" d="M0 0 4 39l8-10 7 15 8-4-8-14 13-1z" strokeLinejoin="round" strokeWidth="2.8"/>
      </defs>
      <rect x="32" y="3" width="602" height="450" fill="url(#dot)" opacity=".6" rx="70"/>
      <g filter="url(#soft)" opacity=".19" fill="#1d5141">
        <ellipse cx="389" cy="408" rx="199" ry="12" /><ellipse cx="209" cy="446" rx="184" ry="11"/>
      </g>
      <g stroke="#152d28" strokeWidth="2.5" strokeLinejoin="round">
        <path d="M358 314h68l10 72 43 14v6H305v-6l43-14z" fill="url(#foot)"/>
        <path d="M303 399h178v4q0 6-9 6H307z" fill="url(#case)"/>
        <rect x="173" y="42" width="443" height="299" rx="18" fill="#a0aca4"/>
        <rect x="171" y="39" width="442" height="298" rx="18" fill="url(#case)"/>
        <rect x="182" y="52" width="420" height="255" rx="9" fill="#112921"/>
        <circle cx="392" cy="46" r="1.5" stroke="none" fill="#25433a"/>
        <circle cx="590" cy="322" r="2.4" stroke="none" fill="#288866"/>
      </g>
      <g clipPath="url(#large)"><use href="#wallpaper" x="184" y="54" width="416" height="251"/></g>
      <g stroke="#152d28" strokeWidth="2.6" strokeLinejoin="round">
        <path d="M120 255v-5h34v5m18 0v-5h58v5" fill="#a9b3aa"/>
        <rect x="27" y="256" width="365" height="183" rx="33" fill="#a9b3aa"/>
        <rect x="27" y="253" width="365" height="183" rx="33" fill="url(#case)"/>
        <rect x="39" y="265" width="340" height="162" rx="22" fill="#0e312b"/>
      </g>
      <g clipPath="url(#small)"><use href="#wallpaper" x="42" y="248" width="334" height="196"/></g>
      <circle cx="58" cy="346" r="5.5" fill="#0e312b"/>
      <g transform="translate(349 294)">
        <circle r="14" fill="#0e312b" opacity=".86"/>
        <path d="M-5-4H5M-5 0H5M-5 4H5" stroke="#b6f5c0" strokeWidth="2" strokeLinecap="round"/>
      </g>
      <g fill="none" stroke="#1a7355" strokeWidth="2.4" strokeLinecap="round">
        <path className="route" d="M79 241v-95q0-44 40-44h40M414 440h105q51 0 51-48v-38" strokeDasharray="6 9" />
        <path d="m150 94 10 8-10 8m411 253 9-10 9 10" strokeWidth="3.4"/>
      </g>
      <g transform="translate(79 149)">
        <circle r="23" fill="#b6f5c0" stroke="#183a2c" strokeWidth="2.3" />
        <path d="M-2 6l-2 2a6 6 0 1 1-8-8l4-4a6 6 0 0 1 8 0m2-2 2-2a6 6 0 1 1 8 8L8 4a6 6 0 0 1-8 0m-5 1L5-5" fill="none" stroke="#14392c" strokeWidth="2.6" strokeLinecap="round" />
      </g>
      <g className="pointer">
        <use href="#mouse" transform="translate(430 180) rotate(-12)" fill="#fcfff8" stroke="#122e25" />
        <g transform="translate(462 207)">
          <rect width="66" height="34" rx="17" fill="#b4ffc2" stroke="#122e25" strokeWidth="2"/>
          <text x="33" y="23" textAnchor="middle" fontWeight="700" fontSize="18" fill="#123227">You</text>
        </g>
        <circle cx="246" cy="352" r="20" fill="#fcfff8" opacity=".38"/>
        <circle cx="246" cy="352" r="11" fill="#fcfff8" opacity=".92" stroke="#122e25" strokeWidth="2.2"/>
      </g>
    </svg>
  )
}
