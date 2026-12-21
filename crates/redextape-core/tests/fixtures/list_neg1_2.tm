tapes 5
start pc0
version 1
encoding unary
width 8
slots 9
result List<Int>
tape 0 #________#________#________#________#________#________#________#________#________#  ; reg

state halt: accept
state overflow:
state pc0:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto wl2s2.s.sk0
state pc1:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto wl3s3.s.sk0
state pc2:
  [* 1 * * *] -> write [* * * * *], move [S R S S S], goto pc2
  [* _ * * *] -> write [* * * * *], move [S L S S S], goto usa4.da.cl.cwb
state pc3:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto wl5s5.s.sk0
state pc4:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto wl6s6.s.sk0
state pc5:
  [* 1 * * *] -> write [* * * * *], move [S R S S S], goto pc5
  [* _ * * *] -> write [* * * * *], move [S L S S S], goto cons7.h.c.cwb
state pc6:
  [* 1 * * *] -> write [* * * * *], move [S R S S S], goto pc6
  [* _ * * *] -> write [* * * * *], move [S L S S S], goto cons8.h.c.cwb
state pc7:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto halt
state wl2s2.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto wl2s2.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto wl2s2.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto wl2s2.s.sk1
state wl2s2.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto wl2s2.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto wl2s2.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto wl2s2.s.sk2
state wl2s2.s.sk2:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto wl2s2.blank
state wl2s2.blank:
  [1 * * * *] -> write [_ * * * *], move [R S S S S], goto wl2s2.blank
  [_ * * * *] -> write [_ * * * *], move [R S S S S], goto wl2s2.blank
  [# * * * *] -> write [* * * * *], move [L S S S S], goto wl2s2.back
state wl2s2.back:
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto wl2s2.back
  [# * * * *] -> write [* * * * *], move [R S S S S], goto wl2s2.start
state wl2s2.start:
  [_ * * * *] -> write [1 * * * *], move [R S S S S], goto wl2s2.m0
state wl2s2.m0:
  [_ * * * *] -> write [1 * * * *], move [R S S S S], goto wl2s2.m1
state wl2s2.m1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto wl2s2.m1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto wl2s2.m1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto wl2s2.r.rw1
state wl2s2.r.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto wl2s2.r.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto wl2s2.r.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto wl2s2.r.rw0
state wl2s2.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto wl2s2.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto wl2s2.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto wl2s2.r.home
state wl2s2.r.home:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto pc1
state wl3s3.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto wl3s3.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto wl3s3.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto wl3s3.s.sk1
state wl3s3.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto wl3s3.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto wl3s3.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto wl3s3.s.sk2
state wl3s3.s.sk2:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto wl3s3.s.sk2
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto wl3s3.s.sk2
  [# * * * *] -> write [* * * * *], move [R S S S S], goto wl3s3.s.sk3
state wl3s3.s.sk3:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto wl3s3.blank
state wl3s3.blank:
  [1 * * * *] -> write [_ * * * *], move [R S S S S], goto wl3s3.blank
  [_ * * * *] -> write [_ * * * *], move [R S S S S], goto wl3s3.blank
  [# * * * *] -> write [* * * * *], move [L S S S S], goto wl3s3.back
state wl3s3.back:
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto wl3s3.back
  [# * * * *] -> write [* * * * *], move [R S S S S], goto wl3s3.start
state wl3s3.start:
  [_ * * * *] -> write [1 * * * *], move [R S S S S], goto wl3s3.m0
state wl3s3.m0:
  [_ * * * *] -> write [1 * * * *], move [R S S S S], goto wl3s3.m1
state wl3s3.m1:
  [_ * * * *] -> write [1 * * * *], move [R S S S S], goto wl3s3.m2
state wl3s3.m2:
  [_ * * * *] -> write [1 * * * *], move [R S S S S], goto wl3s3.m3
state wl3s3.m3:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto wl3s3.m3
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto wl3s3.m3
  [# * * * *] -> write [* * * * *], move [L S S S S], goto wl3s3.r.rw2
state wl3s3.r.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto wl3s3.r.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto wl3s3.r.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto wl3s3.r.rw1
state wl3s3.r.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto wl3s3.r.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto wl3s3.r.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto wl3s3.r.rw0
state wl3s3.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto wl3s3.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto wl3s3.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto wl3s3.r.home
state wl3s3.r.home:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto pc2
state usa4.ap:
  [* 1 * * *] -> write [* * * * *], move [S R S S S], goto usa4.ap
  [* _ * * *] -> write [* * * * *], move [S L S S S], goto usa4.dbp.cl.cwb
state usa4.an:
  [* 1 * * *] -> write [* * * * *], move [S R S S S], goto usa4.an
  [* _ * * *] -> write [* * * * *], move [S L S S S], goto usa4.dbn.cl.cwb
state usa4.da.cl.cwb:
  [* 1 * * *] -> write [* _ * * *], move [S L S S S], goto usa4.da.cl.cwb
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.da.cl.cwh
state usa4.da.cl.cwh:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.s.sk0
state usa4.da.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.s.sk1
state usa4.da.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.s.sk2
state usa4.da.s.sk2:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.da.ev
state usa4.da.ev:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.od
  [_ * * * *] -> write [* * * * *], move [S S S S S], goto usa4.da.ed
state usa4.da.od:
  [1 * * * *] -> write [* 1 * * *], move [R R S S S], goto usa4.da.ev
  [_ * * * *] -> write [* * * * *], move [S S S S S], goto usa4.da.odn
state usa4.da.ed:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.ed
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.ed
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.rp.rw1
state usa4.da.odn:
  [* * * * *] -> write [* 1 * * *], move [S R S S S], goto usa4.da.oa
state usa4.da.oa:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.oa
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.oa
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.rn.rw1
state usa4.da.rp.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.rp.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.rp.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.rp.rw0
state usa4.da.rp.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.rp.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.rp.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.da.rp.home
state usa4.da.rp.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto usa4.da.wp.wk
state usa4.da.wp.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.da.wp.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.da.wp.wkh
state usa4.da.wp.wkh:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dp.s.sk0
state usa4.da.dp.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dp.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dp.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dp.s.sk1
state usa4.da.dp.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dp.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dp.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dp.s.sk2
state usa4.da.dp.s.sk2:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dp.s.sk2
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dp.s.sk2
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dp.s.sk3
state usa4.da.dp.s.sk3:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dp.s.sk3
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dp.s.sk3
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dp.s.sk4
state usa4.da.dp.s.sk4:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dp.s.sk4
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dp.s.sk4
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dp.s.sk5
state usa4.da.dp.s.sk5:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dp.s.sk5
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dp.s.sk5
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dp.s.sk6
state usa4.da.dp.s.sk6:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dp.s.sk6
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dp.s.sk6
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dp.s.sk7
state usa4.da.dp.s.sk7:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.da.dp.bl
state usa4.da.dp.bl:
  [1 * * * *] -> write [_ * * * *], move [R S S S S], goto usa4.da.dp.bl
  [_ * * * *] -> write [_ * * * *], move [R S S S S], goto usa4.da.dp.bl
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dp.bk
state usa4.da.dp.bk:
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dp.bk
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dp.st
state usa4.da.dp.st:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.da.dp.wr
state usa4.da.dp.wr:
  [# * * * *] -> write [* * * * *], move [S S S S S], goto overflow
  [_ 1 * * *] -> write [1 * * * *], move [R R S S S], goto usa4.da.dp.wr
  [* _ * * *] -> write [* * * * *], move [S S S S S], goto usa4.da.dp.rin
state usa4.da.dp.rin:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dp.rin
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dp.rin
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dp.r.rw6
state usa4.da.dp.r.rw6:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dp.r.rw6
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dp.r.rw6
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dp.r.rw5
state usa4.da.dp.r.rw5:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dp.r.rw5
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dp.r.rw5
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dp.r.rw4
state usa4.da.dp.r.rw4:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dp.r.rw4
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dp.r.rw4
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dp.r.rw3
state usa4.da.dp.r.rw3:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dp.r.rw3
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dp.r.rw3
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dp.r.rw2
state usa4.da.dp.r.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dp.r.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dp.r.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dp.r.rw1
state usa4.da.dp.r.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dp.r.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dp.r.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dp.r.rw0
state usa4.da.dp.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dp.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dp.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.da.dp.r.home
state usa4.da.dp.r.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto usa4.da.dp.w.wk
state usa4.da.dp.w.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.da.dp.w.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.da.dp.w.wkh
state usa4.da.dp.w.wkh:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.ap
state usa4.da.rn.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.rn.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.rn.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.rn.rw0
state usa4.da.rn.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.rn.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.rn.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.da.rn.home
state usa4.da.rn.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto usa4.da.wn.wk
state usa4.da.wn.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.da.wn.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.da.wn.wkh
state usa4.da.wn.wkh:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dn.s.sk0
state usa4.da.dn.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dn.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dn.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dn.s.sk1
state usa4.da.dn.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dn.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dn.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dn.s.sk2
state usa4.da.dn.s.sk2:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dn.s.sk2
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dn.s.sk2
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dn.s.sk3
state usa4.da.dn.s.sk3:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dn.s.sk3
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dn.s.sk3
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dn.s.sk4
state usa4.da.dn.s.sk4:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dn.s.sk4
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dn.s.sk4
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dn.s.sk5
state usa4.da.dn.s.sk5:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dn.s.sk5
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dn.s.sk5
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dn.s.sk6
state usa4.da.dn.s.sk6:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dn.s.sk6
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dn.s.sk6
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dn.s.sk7
state usa4.da.dn.s.sk7:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.da.dn.bl
state usa4.da.dn.bl:
  [1 * * * *] -> write [_ * * * *], move [R S S S S], goto usa4.da.dn.bl
  [_ * * * *] -> write [_ * * * *], move [R S S S S], goto usa4.da.dn.bl
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dn.bk
state usa4.da.dn.bk:
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dn.bk
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.da.dn.st
state usa4.da.dn.st:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.da.dn.wr
state usa4.da.dn.wr:
  [# * * * *] -> write [* * * * *], move [S S S S S], goto overflow
  [_ 1 * * *] -> write [1 * * * *], move [R R S S S], goto usa4.da.dn.wr
  [* _ * * *] -> write [* * * * *], move [S S S S S], goto usa4.da.dn.rin
state usa4.da.dn.rin:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dn.rin
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dn.rin
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dn.r.rw6
state usa4.da.dn.r.rw6:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dn.r.rw6
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dn.r.rw6
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dn.r.rw5
state usa4.da.dn.r.rw5:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dn.r.rw5
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dn.r.rw5
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dn.r.rw4
state usa4.da.dn.r.rw4:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dn.r.rw4
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dn.r.rw4
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dn.r.rw3
state usa4.da.dn.r.rw3:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dn.r.rw3
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dn.r.rw3
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dn.r.rw2
state usa4.da.dn.r.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dn.r.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dn.r.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dn.r.rw1
state usa4.da.dn.r.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dn.r.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dn.r.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dn.r.rw0
state usa4.da.dn.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dn.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.da.dn.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.da.dn.r.home
state usa4.da.dn.r.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto usa4.da.dn.w.wk
state usa4.da.dn.w.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.da.dn.w.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.da.dn.w.wkh
state usa4.da.dn.w.wkh:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.an
state usa4.pp:
  [* 1 * * *] -> write [* * * * *], move [S R S S S], goto usa4.pp
  [* _ * * *] -> write [* * * * *], move [S L S S S], goto usa4.m0.c.c.cwb
state usa4.pn:
  [* 1 * * *] -> write [* * * * *], move [S R S S S], goto usa4.pn
  [* _ * * *] -> write [* * * * *], move [S L S S S], goto usa4.c1.c.cwb
state usa4.dbp.cl.cwb:
  [* 1 * * *] -> write [* _ * * *], move [S L S S S], goto usa4.dbp.cl.cwb
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.dbp.cl.cwh
state usa4.dbp.cl.cwh:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.s.sk0
state usa4.dbp.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.s.sk1
state usa4.dbp.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.s.sk2
state usa4.dbp.s.sk2:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.s.sk2
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.s.sk2
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.s.sk3
state usa4.dbp.s.sk3:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.dbp.ev
state usa4.dbp.ev:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.od
  [_ * * * *] -> write [* * * * *], move [S S S S S], goto usa4.dbp.ed
state usa4.dbp.od:
  [1 * * * *] -> write [* 1 * * *], move [R R S S S], goto usa4.dbp.ev
  [_ * * * *] -> write [* * * * *], move [S S S S S], goto usa4.dbp.odn
state usa4.dbp.ed:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.ed
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.ed
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.rp.rw2
state usa4.dbp.odn:
  [* * * * *] -> write [* 1 * * *], move [S R S S S], goto usa4.dbp.oa
state usa4.dbp.oa:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.oa
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.oa
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.rn.rw2
state usa4.dbp.rp.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.rp.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.rp.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.rp.rw1
state usa4.dbp.rp.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.rp.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.rp.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.rp.rw0
state usa4.dbp.rp.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.rp.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.rp.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.dbp.rp.home
state usa4.dbp.rp.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto usa4.dbp.wp.wk
state usa4.dbp.wp.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.dbp.wp.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.dbp.wp.wkh
state usa4.dbp.wp.wkh:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dp.s.sk0
state usa4.dbp.dp.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dp.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dp.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dp.s.sk1
state usa4.dbp.dp.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dp.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dp.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dp.s.sk2
state usa4.dbp.dp.s.sk2:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dp.s.sk2
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dp.s.sk2
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dp.s.sk3
state usa4.dbp.dp.s.sk3:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dp.s.sk3
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dp.s.sk3
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dp.s.sk4
state usa4.dbp.dp.s.sk4:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dp.s.sk4
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dp.s.sk4
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dp.s.sk5
state usa4.dbp.dp.s.sk5:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dp.s.sk5
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dp.s.sk5
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dp.s.sk6
state usa4.dbp.dp.s.sk6:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dp.s.sk6
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dp.s.sk6
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dp.s.sk7
state usa4.dbp.dp.s.sk7:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dp.s.sk7
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dp.s.sk7
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dp.s.sk8
state usa4.dbp.dp.s.sk8:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.dbp.dp.bl
state usa4.dbp.dp.bl:
  [1 * * * *] -> write [_ * * * *], move [R S S S S], goto usa4.dbp.dp.bl
  [_ * * * *] -> write [_ * * * *], move [R S S S S], goto usa4.dbp.dp.bl
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dp.bk
state usa4.dbp.dp.bk:
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dp.bk
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dp.st
state usa4.dbp.dp.st:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.dbp.dp.wr
state usa4.dbp.dp.wr:
  [# * * * *] -> write [* * * * *], move [S S S S S], goto overflow
  [_ 1 * * *] -> write [1 * * * *], move [R R S S S], goto usa4.dbp.dp.wr
  [* _ * * *] -> write [* * * * *], move [S S S S S], goto usa4.dbp.dp.rin
state usa4.dbp.dp.rin:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dp.rin
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dp.rin
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dp.r.rw7
state usa4.dbp.dp.r.rw7:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dp.r.rw7
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dp.r.rw7
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dp.r.rw6
state usa4.dbp.dp.r.rw6:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dp.r.rw6
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dp.r.rw6
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dp.r.rw5
state usa4.dbp.dp.r.rw5:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dp.r.rw5
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dp.r.rw5
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dp.r.rw4
state usa4.dbp.dp.r.rw4:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dp.r.rw4
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dp.r.rw4
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dp.r.rw3
state usa4.dbp.dp.r.rw3:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dp.r.rw3
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dp.r.rw3
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dp.r.rw2
state usa4.dbp.dp.r.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dp.r.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dp.r.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dp.r.rw1
state usa4.dbp.dp.r.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dp.r.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dp.r.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dp.r.rw0
state usa4.dbp.dp.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dp.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dp.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.dbp.dp.r.home
state usa4.dbp.dp.r.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto usa4.dbp.dp.w.wk
state usa4.dbp.dp.w.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.dbp.dp.w.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.dbp.dp.w.wkh
state usa4.dbp.dp.w.wkh:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.pp
state usa4.dbp.rn.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.rn.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.rn.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.rn.rw1
state usa4.dbp.rn.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.rn.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.rn.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.rn.rw0
state usa4.dbp.rn.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.rn.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.rn.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.dbp.rn.home
state usa4.dbp.rn.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto usa4.dbp.wn.wk
state usa4.dbp.wn.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.dbp.wn.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.dbp.wn.wkh
state usa4.dbp.wn.wkh:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dn.s.sk0
state usa4.dbp.dn.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dn.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dn.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dn.s.sk1
state usa4.dbp.dn.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dn.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dn.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dn.s.sk2
state usa4.dbp.dn.s.sk2:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dn.s.sk2
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dn.s.sk2
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dn.s.sk3
state usa4.dbp.dn.s.sk3:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dn.s.sk3
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dn.s.sk3
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dn.s.sk4
state usa4.dbp.dn.s.sk4:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dn.s.sk4
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dn.s.sk4
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dn.s.sk5
state usa4.dbp.dn.s.sk5:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dn.s.sk5
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dn.s.sk5
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dn.s.sk6
state usa4.dbp.dn.s.sk6:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dn.s.sk6
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dn.s.sk6
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dn.s.sk7
state usa4.dbp.dn.s.sk7:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dn.s.sk7
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dn.s.sk7
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dn.s.sk8
state usa4.dbp.dn.s.sk8:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.dbp.dn.bl
state usa4.dbp.dn.bl:
  [1 * * * *] -> write [_ * * * *], move [R S S S S], goto usa4.dbp.dn.bl
  [_ * * * *] -> write [_ * * * *], move [R S S S S], goto usa4.dbp.dn.bl
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dn.bk
state usa4.dbp.dn.bk:
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dn.bk
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbp.dn.st
state usa4.dbp.dn.st:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.dbp.dn.wr
state usa4.dbp.dn.wr:
  [# * * * *] -> write [* * * * *], move [S S S S S], goto overflow
  [_ 1 * * *] -> write [1 * * * *], move [R R S S S], goto usa4.dbp.dn.wr
  [* _ * * *] -> write [* * * * *], move [S S S S S], goto usa4.dbp.dn.rin
state usa4.dbp.dn.rin:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dn.rin
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dn.rin
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dn.r.rw7
state usa4.dbp.dn.r.rw7:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dn.r.rw7
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dn.r.rw7
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dn.r.rw6
state usa4.dbp.dn.r.rw6:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dn.r.rw6
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dn.r.rw6
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dn.r.rw5
state usa4.dbp.dn.r.rw5:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dn.r.rw5
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dn.r.rw5
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dn.r.rw4
state usa4.dbp.dn.r.rw4:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dn.r.rw4
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dn.r.rw4
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dn.r.rw3
state usa4.dbp.dn.r.rw3:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dn.r.rw3
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dn.r.rw3
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dn.r.rw2
state usa4.dbp.dn.r.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dn.r.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dn.r.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dn.r.rw1
state usa4.dbp.dn.r.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dn.r.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dn.r.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dn.r.rw0
state usa4.dbp.dn.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dn.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbp.dn.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.dbp.dn.r.home
state usa4.dbp.dn.r.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto usa4.dbp.dn.w.wk
state usa4.dbp.dn.w.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.dbp.dn.w.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.dbp.dn.w.wkh
state usa4.dbp.dn.w.wkh:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.pn
state usa4.np:
  [* 1 * * *] -> write [* * * * *], move [S R S S S], goto usa4.np
  [* _ * * *] -> write [* * * * *], move [S L S S S], goto usa4.c2.c.cwb
state usa4.nn:
  [* 1 * * *] -> write [* * * * *], move [S R S S S], goto usa4.nn
  [* _ * * *] -> write [* * * * *], move [S L S S S], goto usa4.m3.c.c.cwb
state usa4.dbn.cl.cwb:
  [* 1 * * *] -> write [* _ * * *], move [S L S S S], goto usa4.dbn.cl.cwb
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.dbn.cl.cwh
state usa4.dbn.cl.cwh:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.s.sk0
state usa4.dbn.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.s.sk1
state usa4.dbn.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.s.sk2
state usa4.dbn.s.sk2:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.s.sk2
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.s.sk2
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.s.sk3
state usa4.dbn.s.sk3:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.dbn.ev
state usa4.dbn.ev:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.od
  [_ * * * *] -> write [* * * * *], move [S S S S S], goto usa4.dbn.ed
state usa4.dbn.od:
  [1 * * * *] -> write [* 1 * * *], move [R R S S S], goto usa4.dbn.ev
  [_ * * * *] -> write [* * * * *], move [S S S S S], goto usa4.dbn.odn
state usa4.dbn.ed:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.ed
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.ed
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.rp.rw2
state usa4.dbn.odn:
  [* * * * *] -> write [* 1 * * *], move [S R S S S], goto usa4.dbn.oa
state usa4.dbn.oa:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.oa
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.oa
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.rn.rw2
state usa4.dbn.rp.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.rp.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.rp.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.rp.rw1
state usa4.dbn.rp.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.rp.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.rp.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.rp.rw0
state usa4.dbn.rp.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.rp.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.rp.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.dbn.rp.home
state usa4.dbn.rp.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto usa4.dbn.wp.wk
state usa4.dbn.wp.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.dbn.wp.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.dbn.wp.wkh
state usa4.dbn.wp.wkh:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dp.s.sk0
state usa4.dbn.dp.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dp.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dp.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dp.s.sk1
state usa4.dbn.dp.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dp.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dp.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dp.s.sk2
state usa4.dbn.dp.s.sk2:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dp.s.sk2
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dp.s.sk2
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dp.s.sk3
state usa4.dbn.dp.s.sk3:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dp.s.sk3
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dp.s.sk3
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dp.s.sk4
state usa4.dbn.dp.s.sk4:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dp.s.sk4
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dp.s.sk4
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dp.s.sk5
state usa4.dbn.dp.s.sk5:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dp.s.sk5
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dp.s.sk5
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dp.s.sk6
state usa4.dbn.dp.s.sk6:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dp.s.sk6
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dp.s.sk6
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dp.s.sk7
state usa4.dbn.dp.s.sk7:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dp.s.sk7
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dp.s.sk7
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dp.s.sk8
state usa4.dbn.dp.s.sk8:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.dbn.dp.bl
state usa4.dbn.dp.bl:
  [1 * * * *] -> write [_ * * * *], move [R S S S S], goto usa4.dbn.dp.bl
  [_ * * * *] -> write [_ * * * *], move [R S S S S], goto usa4.dbn.dp.bl
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dp.bk
state usa4.dbn.dp.bk:
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dp.bk
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dp.st
state usa4.dbn.dp.st:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.dbn.dp.wr
state usa4.dbn.dp.wr:
  [# * * * *] -> write [* * * * *], move [S S S S S], goto overflow
  [_ 1 * * *] -> write [1 * * * *], move [R R S S S], goto usa4.dbn.dp.wr
  [* _ * * *] -> write [* * * * *], move [S S S S S], goto usa4.dbn.dp.rin
state usa4.dbn.dp.rin:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dp.rin
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dp.rin
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dp.r.rw7
state usa4.dbn.dp.r.rw7:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dp.r.rw7
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dp.r.rw7
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dp.r.rw6
state usa4.dbn.dp.r.rw6:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dp.r.rw6
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dp.r.rw6
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dp.r.rw5
state usa4.dbn.dp.r.rw5:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dp.r.rw5
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dp.r.rw5
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dp.r.rw4
state usa4.dbn.dp.r.rw4:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dp.r.rw4
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dp.r.rw4
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dp.r.rw3
state usa4.dbn.dp.r.rw3:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dp.r.rw3
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dp.r.rw3
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dp.r.rw2
state usa4.dbn.dp.r.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dp.r.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dp.r.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dp.r.rw1
state usa4.dbn.dp.r.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dp.r.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dp.r.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dp.r.rw0
state usa4.dbn.dp.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dp.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dp.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.dbn.dp.r.home
state usa4.dbn.dp.r.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto usa4.dbn.dp.w.wk
state usa4.dbn.dp.w.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.dbn.dp.w.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.dbn.dp.w.wkh
state usa4.dbn.dp.w.wkh:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.np
state usa4.dbn.rn.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.rn.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.rn.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.rn.rw1
state usa4.dbn.rn.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.rn.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.rn.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.rn.rw0
state usa4.dbn.rn.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.rn.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.rn.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.dbn.rn.home
state usa4.dbn.rn.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto usa4.dbn.wn.wk
state usa4.dbn.wn.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.dbn.wn.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.dbn.wn.wkh
state usa4.dbn.wn.wkh:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dn.s.sk0
state usa4.dbn.dn.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dn.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dn.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dn.s.sk1
state usa4.dbn.dn.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dn.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dn.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dn.s.sk2
state usa4.dbn.dn.s.sk2:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dn.s.sk2
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dn.s.sk2
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dn.s.sk3
state usa4.dbn.dn.s.sk3:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dn.s.sk3
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dn.s.sk3
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dn.s.sk4
state usa4.dbn.dn.s.sk4:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dn.s.sk4
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dn.s.sk4
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dn.s.sk5
state usa4.dbn.dn.s.sk5:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dn.s.sk5
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dn.s.sk5
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dn.s.sk6
state usa4.dbn.dn.s.sk6:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dn.s.sk6
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dn.s.sk6
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dn.s.sk7
state usa4.dbn.dn.s.sk7:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dn.s.sk7
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dn.s.sk7
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dn.s.sk8
state usa4.dbn.dn.s.sk8:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.dbn.dn.bl
state usa4.dbn.dn.bl:
  [1 * * * *] -> write [_ * * * *], move [R S S S S], goto usa4.dbn.dn.bl
  [_ * * * *] -> write [_ * * * *], move [R S S S S], goto usa4.dbn.dn.bl
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dn.bk
state usa4.dbn.dn.bk:
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dn.bk
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.dbn.dn.st
state usa4.dbn.dn.st:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.dbn.dn.wr
state usa4.dbn.dn.wr:
  [# * * * *] -> write [* * * * *], move [S S S S S], goto overflow
  [_ 1 * * *] -> write [1 * * * *], move [R R S S S], goto usa4.dbn.dn.wr
  [* _ * * *] -> write [* * * * *], move [S S S S S], goto usa4.dbn.dn.rin
state usa4.dbn.dn.rin:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dn.rin
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dn.rin
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dn.r.rw7
state usa4.dbn.dn.r.rw7:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dn.r.rw7
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dn.r.rw7
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dn.r.rw6
state usa4.dbn.dn.r.rw6:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dn.r.rw6
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dn.r.rw6
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dn.r.rw5
state usa4.dbn.dn.r.rw5:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dn.r.rw5
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dn.r.rw5
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dn.r.rw4
state usa4.dbn.dn.r.rw4:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dn.r.rw4
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dn.r.rw4
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dn.r.rw3
state usa4.dbn.dn.r.rw3:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dn.r.rw3
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dn.r.rw3
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dn.r.rw2
state usa4.dbn.dn.r.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dn.r.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dn.r.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dn.r.rw1
state usa4.dbn.dn.r.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dn.r.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dn.r.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dn.r.rw0
state usa4.dbn.dn.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dn.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.dbn.dn.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.dbn.dn.r.home
state usa4.dbn.dn.r.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto usa4.dbn.dn.w.wk
state usa4.dbn.dn.w.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.dbn.dn.w.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.dbn.dn.w.wkh
state usa4.dbn.dn.w.wkh:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.nn
state usa4.m0.c.c.cwb:
  [* 1 * * *] -> write [* _ * * *], move [S L S S S], goto usa4.m0.c.c.cwb
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.m0.c.c.cwh
state usa4.m0.c.c.cwh:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.c.s.sk0
state usa4.m0.c.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.c.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.c.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.c.s.sk1
state usa4.m0.c.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.c.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.c.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.c.s.sk2
state usa4.m0.c.s.sk2:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.c.s.sk2
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.c.s.sk2
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.c.s.sk3
state usa4.m0.c.s.sk3:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.c.s.sk3
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.c.s.sk3
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.c.s.sk4
state usa4.m0.c.s.sk4:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.c.s.sk4
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.c.s.sk4
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.c.s.sk5
state usa4.m0.c.s.sk5:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.c.s.sk5
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.c.s.sk5
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.c.s.sk6
state usa4.m0.c.s.sk6:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.c.s.sk6
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.c.s.sk6
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.c.s.sk7
state usa4.m0.c.s.sk7:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.c.s.sk7
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.c.s.sk7
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.c.s.sk8
state usa4.m0.c.s.sk8:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.m0.c.cp
state usa4.m0.c.cp:
  [1 * * * *] -> write [* 1 * * *], move [R R S S S], goto usa4.m0.c.cp
  [_ * * * *] -> write [* * * * *], move [S S S S S], goto usa4.m0.c.rin
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.m0.c.rin
state usa4.m0.c.rin:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.c.rin
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.c.rin
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.c.r.rw7
state usa4.m0.c.r.rw7:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.c.r.rw7
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.c.r.rw7
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.c.r.rw6
state usa4.m0.c.r.rw6:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.c.r.rw6
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.c.r.rw6
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.c.r.rw5
state usa4.m0.c.r.rw5:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.c.r.rw5
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.c.r.rw5
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.c.r.rw4
state usa4.m0.c.r.rw4:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.c.r.rw4
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.c.r.rw4
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.c.r.rw3
state usa4.m0.c.r.rw3:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.c.r.rw3
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.c.r.rw3
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.c.r.rw2
state usa4.m0.c.r.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.c.r.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.c.r.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.c.r.rw1
state usa4.m0.c.r.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.c.r.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.c.r.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.c.r.rw0
state usa4.m0.c.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.c.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.c.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.m0.c.r.home
state usa4.m0.c.r.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto usa4.m0.c.w.wk
state usa4.m0.c.w.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.m0.c.w.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.m0.c.w.wkh
state usa4.m0.c.w.wkh:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.e.s.sk0
state usa4.m0.e.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.e.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.e.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.e.s.sk1
state usa4.m0.e.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.e.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.e.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.e.s.sk2
state usa4.m0.e.s.sk2:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.e.s.sk2
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.e.s.sk2
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.e.s.sk3
state usa4.m0.e.s.sk3:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.e.s.sk3
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.e.s.sk3
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.e.s.sk4
state usa4.m0.e.s.sk4:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.e.s.sk4
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.e.s.sk4
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.e.s.sk5
state usa4.m0.e.s.sk5:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.e.s.sk5
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.e.s.sk5
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.e.s.sk6
state usa4.m0.e.s.sk6:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.e.s.sk6
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.e.s.sk6
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.e.s.sk7
state usa4.m0.e.s.sk7:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.m0.e.lp
state usa4.m0.e.lp:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m0.e.ef
  [_ * * * *] -> write [* * * * *], move [S S S S S], goto usa4.m0.e.rx
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.m0.e.rx
state usa4.m0.e.ef:
  [* 1 * * *] -> write [* * * * *], move [S R S S S], goto usa4.m0.e.ef
  [* _ * * *] -> write [* * * * *], move [S L S S S], goto usa4.m0.e.bk
state usa4.m0.e.rx:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.e.rx
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.e.rx
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.e.r.rw6
state usa4.m0.e.bk:
  [* 1 * * *] -> write [* _ * * *], move [S L S S S], goto usa4.m0.e.hw
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.m0.e.lp
state usa4.m0.e.hw:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.m0.e.hw
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.m0.e.lp
state usa4.m0.e.r.rw6:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.e.r.rw6
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.e.r.rw6
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.e.r.rw5
state usa4.m0.e.r.rw5:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.e.r.rw5
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.e.r.rw5
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.e.r.rw4
state usa4.m0.e.r.rw4:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.e.r.rw4
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.e.r.rw4
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.e.r.rw3
state usa4.m0.e.r.rw3:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.e.r.rw3
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.e.r.rw3
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.e.r.rw2
state usa4.m0.e.r.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.e.r.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.e.r.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.e.r.rw1
state usa4.m0.e.r.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.e.r.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.e.r.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.e.r.rw0
state usa4.m0.e.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.e.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m0.e.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.m0.e.r.home
state usa4.m0.e.r.home:
  [* 1 * * *] -> write [* * * * *], move [S S S S S], goto usa4.bw0
  [* _ * * *] -> write [* * * * *], move [S S S S S], goto usa4.aw0
state usa4.bw0:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.zb0.s.sk0
state usa4.aw0:
  [* 1 * * *] -> write [* * * * *], move [S R S S S], goto usa4.aw0
  [* _ * * *] -> write [* * * * *], move [S L S S S], goto usa4.ma0.c.c.cwb
state usa4.zb0.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.zb0.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.zb0.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.zb0.s.sk1
state usa4.zb0.s.sk1:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.zb0.bl
state usa4.zb0.bl:
  [1 * * * *] -> write [_ * * * *], move [R S S S S], goto usa4.zb0.bl
  [_ * * * *] -> write [_ * * * *], move [R S S S S], goto usa4.zb0.bl
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.zb0.bk
state usa4.zb0.bk:
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.zb0.bk
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.zb0.st
state usa4.zb0.st:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.zb0.fst
state usa4.zb0.wr1:
  [# * * * *] -> write [* * * * *], move [S S S S S], goto overflow
  [_ 1 * * *] -> write [1 * * * *], move [R S S S S], goto usa4.zb0.wr2
  [* _ * * *] -> write [* * * * *], move [S S S S S], goto usa4.zb0.rin
state usa4.zb0.wr2:
  [# * * * *] -> write [* * * * *], move [S S S S S], goto overflow
  [_ 1 * * *] -> write [1 * * * *], move [R R S S S], goto usa4.zb0.wr1
state usa4.zb0.rin:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.zb0.rin
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.zb0.rin
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.zb0.r.rw0
state usa4.zb0.fst:
  [* _ * * *] -> write [* * * * *], move [S S S S S], goto usa4.zb0.rin
  [_ 1 * * *] -> write [1 * * * *], move [R R S S S], goto usa4.zb0.wr1
state usa4.zb0.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.zb0.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.zb0.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.zb0.r.home
state usa4.zb0.r.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto usa4.zb0.w.wk
state usa4.zb0.w.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.zb0.w.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.zb0.w.wkh
state usa4.zb0.w.wkh:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.jn0
state usa4.ma0.c.c.cwb:
  [* 1 * * *] -> write [* _ * * *], move [S L S S S], goto usa4.ma0.c.c.cwb
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.ma0.c.c.cwh
state usa4.ma0.c.c.cwh:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.c.s.sk0
state usa4.ma0.c.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.c.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.c.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.c.s.sk1
state usa4.ma0.c.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.c.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.c.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.c.s.sk2
state usa4.ma0.c.s.sk2:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.c.s.sk2
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.c.s.sk2
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.c.s.sk3
state usa4.ma0.c.s.sk3:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.c.s.sk3
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.c.s.sk3
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.c.s.sk4
state usa4.ma0.c.s.sk4:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.c.s.sk4
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.c.s.sk4
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.c.s.sk5
state usa4.ma0.c.s.sk5:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.c.s.sk5
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.c.s.sk5
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.c.s.sk6
state usa4.ma0.c.s.sk6:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.c.s.sk6
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.c.s.sk6
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.c.s.sk7
state usa4.ma0.c.s.sk7:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.ma0.c.cp
state usa4.ma0.c.cp:
  [1 * * * *] -> write [* 1 * * *], move [R R S S S], goto usa4.ma0.c.cp
  [_ * * * *] -> write [* * * * *], move [S S S S S], goto usa4.ma0.c.rin
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.ma0.c.rin
state usa4.ma0.c.rin:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.c.rin
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.c.rin
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.c.r.rw6
state usa4.ma0.c.r.rw6:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.c.r.rw6
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.c.r.rw6
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.c.r.rw5
state usa4.ma0.c.r.rw5:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.c.r.rw5
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.c.r.rw5
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.c.r.rw4
state usa4.ma0.c.r.rw4:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.c.r.rw4
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.c.r.rw4
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.c.r.rw3
state usa4.ma0.c.r.rw3:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.c.r.rw3
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.c.r.rw3
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.c.r.rw2
state usa4.ma0.c.r.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.c.r.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.c.r.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.c.r.rw1
state usa4.ma0.c.r.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.c.r.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.c.r.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.c.r.rw0
state usa4.ma0.c.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.c.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.c.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.ma0.c.r.home
state usa4.ma0.c.r.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto usa4.ma0.c.w.wk
state usa4.ma0.c.w.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.ma0.c.w.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.ma0.c.w.wkh
state usa4.ma0.c.w.wkh:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.e.s.sk0
state usa4.ma0.e.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.e.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.e.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.e.s.sk1
state usa4.ma0.e.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.e.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.e.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.e.s.sk2
state usa4.ma0.e.s.sk2:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.e.s.sk2
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.e.s.sk2
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.e.s.sk3
state usa4.ma0.e.s.sk3:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.e.s.sk3
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.e.s.sk3
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.e.s.sk4
state usa4.ma0.e.s.sk4:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.e.s.sk4
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.e.s.sk4
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.e.s.sk5
state usa4.ma0.e.s.sk5:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.e.s.sk5
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.e.s.sk5
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.e.s.sk6
state usa4.ma0.e.s.sk6:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.e.s.sk6
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.e.s.sk6
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.e.s.sk7
state usa4.ma0.e.s.sk7:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.e.s.sk7
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.e.s.sk7
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.e.s.sk8
state usa4.ma0.e.s.sk8:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.ma0.e.lp
state usa4.ma0.e.lp:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma0.e.ef
  [_ * * * *] -> write [* * * * *], move [S S S S S], goto usa4.ma0.e.rx
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.ma0.e.rx
state usa4.ma0.e.ef:
  [* 1 * * *] -> write [* * * * *], move [S R S S S], goto usa4.ma0.e.ef
  [* _ * * *] -> write [* * * * *], move [S L S S S], goto usa4.ma0.e.bk
state usa4.ma0.e.rx:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.e.rx
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.e.rx
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.e.r.rw7
state usa4.ma0.e.bk:
  [* 1 * * *] -> write [* _ * * *], move [S L S S S], goto usa4.ma0.e.hw
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.ma0.e.lp
state usa4.ma0.e.hw:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.ma0.e.hw
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.ma0.e.lp
state usa4.ma0.e.r.rw7:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.e.r.rw7
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.e.r.rw7
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.e.r.rw6
state usa4.ma0.e.r.rw6:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.e.r.rw6
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.e.r.rw6
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.e.r.rw5
state usa4.ma0.e.r.rw5:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.e.r.rw5
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.e.r.rw5
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.e.r.rw4
state usa4.ma0.e.r.rw4:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.e.r.rw4
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.e.r.rw4
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.e.r.rw3
state usa4.ma0.e.r.rw3:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.e.r.rw3
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.e.r.rw3
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.e.r.rw2
state usa4.ma0.e.r.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.e.r.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.e.r.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.e.r.rw1
state usa4.ma0.e.r.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.e.r.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.e.r.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.e.r.rw0
state usa4.ma0.e.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.e.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma0.e.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.ma0.e.r.home
state usa4.ma0.e.r.home:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.za0.s.sk0
state usa4.za0.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.za0.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.za0.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.za0.s.sk1
state usa4.za0.s.sk1:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.za0.bl
state usa4.za0.bl:
  [1 * * * *] -> write [_ * * * *], move [R S S S S], goto usa4.za0.bl
  [_ * * * *] -> write [_ * * * *], move [R S S S S], goto usa4.za0.bl
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.za0.bk
state usa4.za0.bk:
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.za0.bk
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.za0.st
state usa4.za0.st:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.za0.wr1
state usa4.za0.wr1:
  [# * * * *] -> write [* * * * *], move [S S S S S], goto overflow
  [_ 1 * * *] -> write [1 * * * *], move [R S S S S], goto usa4.za0.wr2
  [* _ * * *] -> write [* * * * *], move [S S S S S], goto usa4.za0.rin
state usa4.za0.wr2:
  [# * * * *] -> write [* * * * *], move [S S S S S], goto overflow
  [_ 1 * * *] -> write [1 * * * *], move [R R S S S], goto usa4.za0.wr1
state usa4.za0.rin:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.za0.rin
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.za0.rin
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.za0.r.rw0
state usa4.za0.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.za0.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.za0.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.za0.r.home
state usa4.za0.r.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto usa4.za0.w.wk
state usa4.za0.w.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.za0.w.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.za0.w.wkh
state usa4.za0.w.wkh:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.jn0
state usa4.jn0:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto pc3
state usa4.c1.c.cwb:
  [* 1 * * *] -> write [* _ * * *], move [S L S S S], goto usa4.c1.c.cwb
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.c1.c.cwh
state usa4.c1.c.cwh:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c1.s.sk0
state usa4.c1.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c1.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c1.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c1.s.sk1
state usa4.c1.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c1.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c1.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c1.s.sk2
state usa4.c1.s.sk2:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c1.s.sk2
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c1.s.sk2
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c1.s.sk3
state usa4.c1.s.sk3:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c1.s.sk3
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c1.s.sk3
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c1.s.sk4
state usa4.c1.s.sk4:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c1.s.sk4
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c1.s.sk4
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c1.s.sk5
state usa4.c1.s.sk5:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c1.s.sk5
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c1.s.sk5
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c1.s.sk6
state usa4.c1.s.sk6:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c1.s.sk6
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c1.s.sk6
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c1.s.sk7
state usa4.c1.s.sk7:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.c1.cp
state usa4.c1.cp:
  [1 * * * *] -> write [* 1 * * *], move [R R S S S], goto usa4.c1.cp
  [_ * * * *] -> write [* * * * *], move [S S S S S], goto usa4.c1.rin
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.c1.rin
state usa4.c1.rin:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c1.rin
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c1.rin
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c1.r.rw6
state usa4.c1.r.rw6:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c1.r.rw6
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c1.r.rw6
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c1.r.rw5
state usa4.c1.r.rw5:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c1.r.rw5
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c1.r.rw5
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c1.r.rw4
state usa4.c1.r.rw4:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c1.r.rw4
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c1.r.rw4
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c1.r.rw3
state usa4.c1.r.rw3:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c1.r.rw3
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c1.r.rw3
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c1.r.rw2
state usa4.c1.r.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c1.r.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c1.r.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c1.r.rw1
state usa4.c1.r.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c1.r.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c1.r.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c1.r.rw0
state usa4.c1.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c1.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c1.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.c1.r.home
state usa4.c1.r.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto usa4.c1.w.wk
state usa4.c1.w.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.c1.w.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.c1.w.wkh
state usa4.c1.w.wkh:
  [* 1 * * *] -> write [* * * * *], move [S R S S S], goto usa4.c1.w.wkh
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s1.s.sk0
state usa4.s1.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s1.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s1.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s1.s.sk1
state usa4.s1.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s1.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s1.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s1.s.sk2
state usa4.s1.s.sk2:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s1.s.sk2
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s1.s.sk2
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s1.s.sk3
state usa4.s1.s.sk3:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s1.s.sk3
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s1.s.sk3
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s1.s.sk4
state usa4.s1.s.sk4:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s1.s.sk4
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s1.s.sk4
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s1.s.sk5
state usa4.s1.s.sk5:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s1.s.sk5
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s1.s.sk5
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s1.s.sk6
state usa4.s1.s.sk6:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s1.s.sk6
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s1.s.sk6
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s1.s.sk7
state usa4.s1.s.sk7:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s1.s.sk7
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s1.s.sk7
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s1.s.sk8
state usa4.s1.s.sk8:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.s1.cp
state usa4.s1.cp:
  [1 * * * *] -> write [* 1 * * *], move [R R S S S], goto usa4.s1.cp
  [_ * * * *] -> write [* * * * *], move [S S S S S], goto usa4.s1.rin
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.s1.rin
state usa4.s1.rin:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s1.rin
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s1.rin
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s1.r.rw7
state usa4.s1.r.rw7:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s1.r.rw7
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s1.r.rw7
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s1.r.rw6
state usa4.s1.r.rw6:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s1.r.rw6
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s1.r.rw6
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s1.r.rw5
state usa4.s1.r.rw5:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s1.r.rw5
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s1.r.rw5
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s1.r.rw4
state usa4.s1.r.rw4:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s1.r.rw4
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s1.r.rw4
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s1.r.rw3
state usa4.s1.r.rw3:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s1.r.rw3
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s1.r.rw3
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s1.r.rw2
state usa4.s1.r.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s1.r.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s1.r.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s1.r.rw1
state usa4.s1.r.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s1.r.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s1.r.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s1.r.rw0
state usa4.s1.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s1.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s1.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.s1.r.home
state usa4.s1.r.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto usa4.s1.w.wk
state usa4.s1.w.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.s1.w.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.s1.w.wkh
state usa4.s1.w.wkh:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.z1.s.sk0
state usa4.z1.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.z1.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.z1.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.z1.s.sk1
state usa4.z1.s.sk1:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.z1.bl
state usa4.z1.bl:
  [1 * * * *] -> write [_ * * * *], move [R S S S S], goto usa4.z1.bl
  [_ * * * *] -> write [_ * * * *], move [R S S S S], goto usa4.z1.bl
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.z1.bk
state usa4.z1.bk:
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.z1.bk
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.z1.st
state usa4.z1.st:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.z1.wr1
state usa4.z1.wr1:
  [# * * * *] -> write [* * * * *], move [S S S S S], goto overflow
  [_ 1 * * *] -> write [1 * * * *], move [R S S S S], goto usa4.z1.wr2
  [* _ * * *] -> write [* * * * *], move [S S S S S], goto usa4.z1.rin
state usa4.z1.wr2:
  [# * * * *] -> write [* * * * *], move [S S S S S], goto overflow
  [_ 1 * * *] -> write [1 * * * *], move [R R S S S], goto usa4.z1.wr1
state usa4.z1.rin:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.z1.rin
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.z1.rin
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.z1.r.rw0
state usa4.z1.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.z1.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.z1.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.z1.r.home
state usa4.z1.r.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto usa4.z1.w.wk
state usa4.z1.w.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.z1.w.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.z1.w.wkh
state usa4.z1.w.wkh:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto pc3
state usa4.c2.c.cwb:
  [* 1 * * *] -> write [* _ * * *], move [S L S S S], goto usa4.c2.c.cwb
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.c2.c.cwh
state usa4.c2.c.cwh:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c2.s.sk0
state usa4.c2.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c2.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c2.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c2.s.sk1
state usa4.c2.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c2.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c2.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c2.s.sk2
state usa4.c2.s.sk2:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c2.s.sk2
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c2.s.sk2
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c2.s.sk3
state usa4.c2.s.sk3:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c2.s.sk3
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c2.s.sk3
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c2.s.sk4
state usa4.c2.s.sk4:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c2.s.sk4
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c2.s.sk4
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c2.s.sk5
state usa4.c2.s.sk5:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c2.s.sk5
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c2.s.sk5
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c2.s.sk6
state usa4.c2.s.sk6:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c2.s.sk6
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c2.s.sk6
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.c2.s.sk7
state usa4.c2.s.sk7:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.c2.cp
state usa4.c2.cp:
  [1 * * * *] -> write [* 1 * * *], move [R R S S S], goto usa4.c2.cp
  [_ * * * *] -> write [* * * * *], move [S S S S S], goto usa4.c2.rin
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.c2.rin
state usa4.c2.rin:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c2.rin
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c2.rin
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c2.r.rw6
state usa4.c2.r.rw6:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c2.r.rw6
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c2.r.rw6
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c2.r.rw5
state usa4.c2.r.rw5:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c2.r.rw5
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c2.r.rw5
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c2.r.rw4
state usa4.c2.r.rw4:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c2.r.rw4
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c2.r.rw4
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c2.r.rw3
state usa4.c2.r.rw3:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c2.r.rw3
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c2.r.rw3
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c2.r.rw2
state usa4.c2.r.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c2.r.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c2.r.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c2.r.rw1
state usa4.c2.r.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c2.r.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c2.r.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c2.r.rw0
state usa4.c2.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c2.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.c2.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.c2.r.home
state usa4.c2.r.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto usa4.c2.w.wk
state usa4.c2.w.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.c2.w.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.c2.w.wkh
state usa4.c2.w.wkh:
  [* 1 * * *] -> write [* * * * *], move [S R S S S], goto usa4.c2.w.wkh
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s2.s.sk0
state usa4.s2.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s2.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s2.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s2.s.sk1
state usa4.s2.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s2.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s2.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s2.s.sk2
state usa4.s2.s.sk2:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s2.s.sk2
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s2.s.sk2
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s2.s.sk3
state usa4.s2.s.sk3:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s2.s.sk3
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s2.s.sk3
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s2.s.sk4
state usa4.s2.s.sk4:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s2.s.sk4
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s2.s.sk4
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s2.s.sk5
state usa4.s2.s.sk5:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s2.s.sk5
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s2.s.sk5
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s2.s.sk6
state usa4.s2.s.sk6:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s2.s.sk6
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s2.s.sk6
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s2.s.sk7
state usa4.s2.s.sk7:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s2.s.sk7
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s2.s.sk7
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.s2.s.sk8
state usa4.s2.s.sk8:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.s2.cp
state usa4.s2.cp:
  [1 * * * *] -> write [* 1 * * *], move [R R S S S], goto usa4.s2.cp
  [_ * * * *] -> write [* * * * *], move [S S S S S], goto usa4.s2.rin
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.s2.rin
state usa4.s2.rin:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s2.rin
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s2.rin
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s2.r.rw7
state usa4.s2.r.rw7:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s2.r.rw7
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s2.r.rw7
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s2.r.rw6
state usa4.s2.r.rw6:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s2.r.rw6
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s2.r.rw6
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s2.r.rw5
state usa4.s2.r.rw5:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s2.r.rw5
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s2.r.rw5
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s2.r.rw4
state usa4.s2.r.rw4:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s2.r.rw4
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s2.r.rw4
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s2.r.rw3
state usa4.s2.r.rw3:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s2.r.rw3
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s2.r.rw3
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s2.r.rw2
state usa4.s2.r.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s2.r.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s2.r.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s2.r.rw1
state usa4.s2.r.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s2.r.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s2.r.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s2.r.rw0
state usa4.s2.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s2.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.s2.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.s2.r.home
state usa4.s2.r.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto usa4.s2.w.wk
state usa4.s2.w.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.s2.w.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.s2.w.wkh
state usa4.s2.w.wkh:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.z2.s.sk0
state usa4.z2.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.z2.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.z2.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.z2.s.sk1
state usa4.z2.s.sk1:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.z2.bl
state usa4.z2.bl:
  [1 * * * *] -> write [_ * * * *], move [R S S S S], goto usa4.z2.bl
  [_ * * * *] -> write [_ * * * *], move [R S S S S], goto usa4.z2.bl
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.z2.bk
state usa4.z2.bk:
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.z2.bk
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.z2.st
state usa4.z2.st:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.z2.fst
state usa4.z2.wr1:
  [# * * * *] -> write [* * * * *], move [S S S S S], goto overflow
  [_ 1 * * *] -> write [1 * * * *], move [R S S S S], goto usa4.z2.wr2
  [* _ * * *] -> write [* * * * *], move [S S S S S], goto usa4.z2.rin
state usa4.z2.wr2:
  [# * * * *] -> write [* * * * *], move [S S S S S], goto overflow
  [_ 1 * * *] -> write [1 * * * *], move [R R S S S], goto usa4.z2.wr1
state usa4.z2.rin:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.z2.rin
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.z2.rin
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.z2.r.rw0
state usa4.z2.fst:
  [* _ * * *] -> write [* * * * *], move [S S S S S], goto usa4.z2.rin
  [_ 1 * * *] -> write [1 * * * *], move [R R S S S], goto usa4.z2.wr1
state usa4.z2.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.z2.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.z2.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.z2.r.home
state usa4.z2.r.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto usa4.z2.w.wk
state usa4.z2.w.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.z2.w.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.z2.w.wkh
state usa4.z2.w.wkh:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto pc3
state usa4.m3.c.c.cwb:
  [* 1 * * *] -> write [* _ * * *], move [S L S S S], goto usa4.m3.c.c.cwb
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.m3.c.c.cwh
state usa4.m3.c.c.cwh:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.c.s.sk0
state usa4.m3.c.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.c.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.c.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.c.s.sk1
state usa4.m3.c.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.c.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.c.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.c.s.sk2
state usa4.m3.c.s.sk2:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.c.s.sk2
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.c.s.sk2
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.c.s.sk3
state usa4.m3.c.s.sk3:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.c.s.sk3
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.c.s.sk3
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.c.s.sk4
state usa4.m3.c.s.sk4:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.c.s.sk4
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.c.s.sk4
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.c.s.sk5
state usa4.m3.c.s.sk5:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.c.s.sk5
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.c.s.sk5
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.c.s.sk6
state usa4.m3.c.s.sk6:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.c.s.sk6
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.c.s.sk6
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.c.s.sk7
state usa4.m3.c.s.sk7:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.c.s.sk7
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.c.s.sk7
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.c.s.sk8
state usa4.m3.c.s.sk8:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.m3.c.cp
state usa4.m3.c.cp:
  [1 * * * *] -> write [* 1 * * *], move [R R S S S], goto usa4.m3.c.cp
  [_ * * * *] -> write [* * * * *], move [S S S S S], goto usa4.m3.c.rin
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.m3.c.rin
state usa4.m3.c.rin:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.c.rin
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.c.rin
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.c.r.rw7
state usa4.m3.c.r.rw7:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.c.r.rw7
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.c.r.rw7
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.c.r.rw6
state usa4.m3.c.r.rw6:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.c.r.rw6
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.c.r.rw6
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.c.r.rw5
state usa4.m3.c.r.rw5:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.c.r.rw5
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.c.r.rw5
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.c.r.rw4
state usa4.m3.c.r.rw4:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.c.r.rw4
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.c.r.rw4
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.c.r.rw3
state usa4.m3.c.r.rw3:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.c.r.rw3
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.c.r.rw3
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.c.r.rw2
state usa4.m3.c.r.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.c.r.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.c.r.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.c.r.rw1
state usa4.m3.c.r.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.c.r.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.c.r.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.c.r.rw0
state usa4.m3.c.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.c.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.c.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.m3.c.r.home
state usa4.m3.c.r.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto usa4.m3.c.w.wk
state usa4.m3.c.w.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.m3.c.w.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.m3.c.w.wkh
state usa4.m3.c.w.wkh:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.e.s.sk0
state usa4.m3.e.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.e.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.e.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.e.s.sk1
state usa4.m3.e.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.e.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.e.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.e.s.sk2
state usa4.m3.e.s.sk2:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.e.s.sk2
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.e.s.sk2
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.e.s.sk3
state usa4.m3.e.s.sk3:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.e.s.sk3
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.e.s.sk3
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.e.s.sk4
state usa4.m3.e.s.sk4:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.e.s.sk4
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.e.s.sk4
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.e.s.sk5
state usa4.m3.e.s.sk5:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.e.s.sk5
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.e.s.sk5
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.e.s.sk6
state usa4.m3.e.s.sk6:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.e.s.sk6
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.e.s.sk6
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.e.s.sk7
state usa4.m3.e.s.sk7:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.m3.e.lp
state usa4.m3.e.lp:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.m3.e.ef
  [_ * * * *] -> write [* * * * *], move [S S S S S], goto usa4.m3.e.rx
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.m3.e.rx
state usa4.m3.e.ef:
  [* 1 * * *] -> write [* * * * *], move [S R S S S], goto usa4.m3.e.ef
  [* _ * * *] -> write [* * * * *], move [S L S S S], goto usa4.m3.e.bk
state usa4.m3.e.rx:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.e.rx
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.e.rx
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.e.r.rw6
state usa4.m3.e.bk:
  [* 1 * * *] -> write [* _ * * *], move [S L S S S], goto usa4.m3.e.hw
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.m3.e.lp
state usa4.m3.e.hw:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.m3.e.hw
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.m3.e.lp
state usa4.m3.e.r.rw6:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.e.r.rw6
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.e.r.rw6
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.e.r.rw5
state usa4.m3.e.r.rw5:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.e.r.rw5
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.e.r.rw5
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.e.r.rw4
state usa4.m3.e.r.rw4:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.e.r.rw4
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.e.r.rw4
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.e.r.rw3
state usa4.m3.e.r.rw3:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.e.r.rw3
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.e.r.rw3
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.e.r.rw2
state usa4.m3.e.r.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.e.r.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.e.r.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.e.r.rw1
state usa4.m3.e.r.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.e.r.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.e.r.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.e.r.rw0
state usa4.m3.e.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.e.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.m3.e.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.m3.e.r.home
state usa4.m3.e.r.home:
  [* 1 * * *] -> write [* * * * *], move [S S S S S], goto usa4.bw3
  [* _ * * *] -> write [* * * * *], move [S S S S S], goto usa4.aw3
state usa4.bw3:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.zb3.s.sk0
state usa4.aw3:
  [* 1 * * *] -> write [* * * * *], move [S R S S S], goto usa4.aw3
  [* _ * * *] -> write [* * * * *], move [S L S S S], goto usa4.ma3.c.c.cwb
state usa4.zb3.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.zb3.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.zb3.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.zb3.s.sk1
state usa4.zb3.s.sk1:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.zb3.bl
state usa4.zb3.bl:
  [1 * * * *] -> write [_ * * * *], move [R S S S S], goto usa4.zb3.bl
  [_ * * * *] -> write [_ * * * *], move [R S S S S], goto usa4.zb3.bl
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.zb3.bk
state usa4.zb3.bk:
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.zb3.bk
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.zb3.st
state usa4.zb3.st:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.zb3.wr1
state usa4.zb3.wr1:
  [# * * * *] -> write [* * * * *], move [S S S S S], goto overflow
  [_ 1 * * *] -> write [1 * * * *], move [R S S S S], goto usa4.zb3.wr2
  [* _ * * *] -> write [* * * * *], move [S S S S S], goto usa4.zb3.rin
state usa4.zb3.wr2:
  [# * * * *] -> write [* * * * *], move [S S S S S], goto overflow
  [_ 1 * * *] -> write [1 * * * *], move [R R S S S], goto usa4.zb3.wr1
state usa4.zb3.rin:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.zb3.rin
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.zb3.rin
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.zb3.r.rw0
state usa4.zb3.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.zb3.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.zb3.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.zb3.r.home
state usa4.zb3.r.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto usa4.zb3.w.wk
state usa4.zb3.w.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.zb3.w.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.zb3.w.wkh
state usa4.zb3.w.wkh:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.jn3
state usa4.ma3.c.c.cwb:
  [* 1 * * *] -> write [* _ * * *], move [S L S S S], goto usa4.ma3.c.c.cwb
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.ma3.c.c.cwh
state usa4.ma3.c.c.cwh:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.c.s.sk0
state usa4.ma3.c.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.c.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.c.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.c.s.sk1
state usa4.ma3.c.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.c.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.c.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.c.s.sk2
state usa4.ma3.c.s.sk2:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.c.s.sk2
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.c.s.sk2
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.c.s.sk3
state usa4.ma3.c.s.sk3:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.c.s.sk3
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.c.s.sk3
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.c.s.sk4
state usa4.ma3.c.s.sk4:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.c.s.sk4
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.c.s.sk4
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.c.s.sk5
state usa4.ma3.c.s.sk5:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.c.s.sk5
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.c.s.sk5
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.c.s.sk6
state usa4.ma3.c.s.sk6:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.c.s.sk6
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.c.s.sk6
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.c.s.sk7
state usa4.ma3.c.s.sk7:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.ma3.c.cp
state usa4.ma3.c.cp:
  [1 * * * *] -> write [* 1 * * *], move [R R S S S], goto usa4.ma3.c.cp
  [_ * * * *] -> write [* * * * *], move [S S S S S], goto usa4.ma3.c.rin
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.ma3.c.rin
state usa4.ma3.c.rin:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.c.rin
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.c.rin
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.c.r.rw6
state usa4.ma3.c.r.rw6:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.c.r.rw6
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.c.r.rw6
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.c.r.rw5
state usa4.ma3.c.r.rw5:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.c.r.rw5
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.c.r.rw5
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.c.r.rw4
state usa4.ma3.c.r.rw4:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.c.r.rw4
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.c.r.rw4
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.c.r.rw3
state usa4.ma3.c.r.rw3:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.c.r.rw3
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.c.r.rw3
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.c.r.rw2
state usa4.ma3.c.r.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.c.r.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.c.r.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.c.r.rw1
state usa4.ma3.c.r.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.c.r.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.c.r.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.c.r.rw0
state usa4.ma3.c.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.c.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.c.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.ma3.c.r.home
state usa4.ma3.c.r.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto usa4.ma3.c.w.wk
state usa4.ma3.c.w.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.ma3.c.w.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.ma3.c.w.wkh
state usa4.ma3.c.w.wkh:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.e.s.sk0
state usa4.ma3.e.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.e.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.e.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.e.s.sk1
state usa4.ma3.e.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.e.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.e.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.e.s.sk2
state usa4.ma3.e.s.sk2:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.e.s.sk2
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.e.s.sk2
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.e.s.sk3
state usa4.ma3.e.s.sk3:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.e.s.sk3
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.e.s.sk3
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.e.s.sk4
state usa4.ma3.e.s.sk4:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.e.s.sk4
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.e.s.sk4
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.e.s.sk5
state usa4.ma3.e.s.sk5:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.e.s.sk5
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.e.s.sk5
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.e.s.sk6
state usa4.ma3.e.s.sk6:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.e.s.sk6
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.e.s.sk6
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.e.s.sk7
state usa4.ma3.e.s.sk7:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.e.s.sk7
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.e.s.sk7
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.e.s.sk8
state usa4.ma3.e.s.sk8:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.ma3.e.lp
state usa4.ma3.e.lp:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.ma3.e.ef
  [_ * * * *] -> write [* * * * *], move [S S S S S], goto usa4.ma3.e.rx
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.ma3.e.rx
state usa4.ma3.e.ef:
  [* 1 * * *] -> write [* * * * *], move [S R S S S], goto usa4.ma3.e.ef
  [* _ * * *] -> write [* * * * *], move [S L S S S], goto usa4.ma3.e.bk
state usa4.ma3.e.rx:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.e.rx
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.e.rx
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.e.r.rw7
state usa4.ma3.e.bk:
  [* 1 * * *] -> write [* _ * * *], move [S L S S S], goto usa4.ma3.e.hw
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.ma3.e.lp
state usa4.ma3.e.hw:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.ma3.e.hw
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.ma3.e.lp
state usa4.ma3.e.r.rw7:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.e.r.rw7
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.e.r.rw7
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.e.r.rw6
state usa4.ma3.e.r.rw6:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.e.r.rw6
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.e.r.rw6
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.e.r.rw5
state usa4.ma3.e.r.rw5:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.e.r.rw5
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.e.r.rw5
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.e.r.rw4
state usa4.ma3.e.r.rw4:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.e.r.rw4
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.e.r.rw4
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.e.r.rw3
state usa4.ma3.e.r.rw3:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.e.r.rw3
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.e.r.rw3
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.e.r.rw2
state usa4.ma3.e.r.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.e.r.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.e.r.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.e.r.rw1
state usa4.ma3.e.r.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.e.r.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.e.r.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.e.r.rw0
state usa4.ma3.e.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.e.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.ma3.e.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.ma3.e.r.home
state usa4.ma3.e.r.home:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.za3.s.sk0
state usa4.za3.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto usa4.za3.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto usa4.za3.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.za3.s.sk1
state usa4.za3.s.sk1:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.za3.bl
state usa4.za3.bl:
  [1 * * * *] -> write [_ * * * *], move [R S S S S], goto usa4.za3.bl
  [_ * * * *] -> write [_ * * * *], move [R S S S S], goto usa4.za3.bl
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.za3.bk
state usa4.za3.bk:
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.za3.bk
  [# * * * *] -> write [* * * * *], move [R S S S S], goto usa4.za3.st
state usa4.za3.st:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.za3.fst
state usa4.za3.wr1:
  [# * * * *] -> write [* * * * *], move [S S S S S], goto overflow
  [_ 1 * * *] -> write [1 * * * *], move [R S S S S], goto usa4.za3.wr2
  [* _ * * *] -> write [* * * * *], move [S S S S S], goto usa4.za3.rin
state usa4.za3.wr2:
  [# * * * *] -> write [* * * * *], move [S S S S S], goto overflow
  [_ 1 * * *] -> write [1 * * * *], move [R R S S S], goto usa4.za3.wr1
state usa4.za3.rin:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.za3.rin
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.za3.rin
  [# * * * *] -> write [* * * * *], move [L S S S S], goto usa4.za3.r.rw0
state usa4.za3.fst:
  [* _ * * *] -> write [* * * * *], move [S S S S S], goto usa4.za3.rin
  [_ 1 * * *] -> write [1 * * * *], move [R R S S S], goto usa4.za3.wr1
state usa4.za3.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto usa4.za3.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto usa4.za3.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto usa4.za3.r.home
state usa4.za3.r.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto usa4.za3.w.wk
state usa4.za3.w.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto usa4.za3.w.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto usa4.za3.w.wkh
state usa4.za3.w.wkh:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto usa4.jn3
state usa4.jn3:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto pc3
state wl5s5.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto wl5s5.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto wl5s5.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto wl5s5.s.sk1
state wl5s5.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto wl5s5.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto wl5s5.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto wl5s5.s.sk2
state wl5s5.s.sk2:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto wl5s5.s.sk2
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto wl5s5.s.sk2
  [# * * * *] -> write [* * * * *], move [R S S S S], goto wl5s5.s.sk3
state wl5s5.s.sk3:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto wl5s5.s.sk3
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto wl5s5.s.sk3
  [# * * * *] -> write [* * * * *], move [R S S S S], goto wl5s5.s.sk4
state wl5s5.s.sk4:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto wl5s5.s.sk4
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto wl5s5.s.sk4
  [# * * * *] -> write [* * * * *], move [R S S S S], goto wl5s5.s.sk5
state wl5s5.s.sk5:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto wl5s5.blank
state wl5s5.blank:
  [1 * * * *] -> write [_ * * * *], move [R S S S S], goto wl5s5.blank
  [_ * * * *] -> write [_ * * * *], move [R S S S S], goto wl5s5.blank
  [# * * * *] -> write [* * * * *], move [L S S S S], goto wl5s5.back
state wl5s5.back:
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto wl5s5.back
  [# * * * *] -> write [* * * * *], move [R S S S S], goto wl5s5.start
state wl5s5.start:
  [_ * * * *] -> write [1 * * * *], move [R S S S S], goto wl5s5.m0
state wl5s5.m0:
  [_ * * * *] -> write [1 * * * *], move [R S S S S], goto wl5s5.m1
state wl5s5.m1:
  [_ * * * *] -> write [1 * * * *], move [R S S S S], goto wl5s5.m2
state wl5s5.m2:
  [_ * * * *] -> write [1 * * * *], move [R S S S S], goto wl5s5.m3
state wl5s5.m3:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto wl5s5.m3
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto wl5s5.m3
  [# * * * *] -> write [* * * * *], move [L S S S S], goto wl5s5.r.rw4
state wl5s5.r.rw4:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto wl5s5.r.rw4
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto wl5s5.r.rw4
  [# * * * *] -> write [* * * * *], move [L S S S S], goto wl5s5.r.rw3
state wl5s5.r.rw3:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto wl5s5.r.rw3
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto wl5s5.r.rw3
  [# * * * *] -> write [* * * * *], move [L S S S S], goto wl5s5.r.rw2
state wl5s5.r.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto wl5s5.r.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto wl5s5.r.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto wl5s5.r.rw1
state wl5s5.r.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto wl5s5.r.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto wl5s5.r.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto wl5s5.r.rw0
state wl5s5.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto wl5s5.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto wl5s5.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto wl5s5.r.home
state wl5s5.r.home:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto pc4
state wl6s6.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto wl6s6.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto wl6s6.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto wl6s6.s.sk1
state wl6s6.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto wl6s6.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto wl6s6.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto wl6s6.s.sk2
state wl6s6.s.sk2:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto wl6s6.s.sk2
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto wl6s6.s.sk2
  [# * * * *] -> write [* * * * *], move [R S S S S], goto wl6s6.s.sk3
state wl6s6.s.sk3:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto wl6s6.s.sk3
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto wl6s6.s.sk3
  [# * * * *] -> write [* * * * *], move [R S S S S], goto wl6s6.s.sk4
state wl6s6.s.sk4:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto wl6s6.s.sk4
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto wl6s6.s.sk4
  [# * * * *] -> write [* * * * *], move [R S S S S], goto wl6s6.s.sk5
state wl6s6.s.sk5:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto wl6s6.s.sk5
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto wl6s6.s.sk5
  [# * * * *] -> write [* * * * *], move [R S S S S], goto wl6s6.s.sk6
state wl6s6.s.sk6:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto wl6s6.blank
state wl6s6.blank:
  [1 * * * *] -> write [_ * * * *], move [R S S S S], goto wl6s6.blank
  [_ * * * *] -> write [_ * * * *], move [R S S S S], goto wl6s6.blank
  [# * * * *] -> write [* * * * *], move [L S S S S], goto wl6s6.back
state wl6s6.back:
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto wl6s6.back
  [# * * * *] -> write [* * * * *], move [R S S S S], goto wl6s6.start
state wl6s6.start:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto wl6s6.start
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto wl6s6.start
  [# * * * *] -> write [* * * * *], move [L S S S S], goto wl6s6.r.rw5
state wl6s6.r.rw5:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto wl6s6.r.rw5
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto wl6s6.r.rw5
  [# * * * *] -> write [* * * * *], move [L S S S S], goto wl6s6.r.rw4
state wl6s6.r.rw4:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto wl6s6.r.rw4
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto wl6s6.r.rw4
  [# * * * *] -> write [* * * * *], move [L S S S S], goto wl6s6.r.rw3
state wl6s6.r.rw3:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto wl6s6.r.rw3
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto wl6s6.r.rw3
  [# * * * *] -> write [* * * * *], move [L S S S S], goto wl6s6.r.rw2
state wl6s6.r.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto wl6s6.r.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto wl6s6.r.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto wl6s6.r.rw1
state wl6s6.r.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto wl6s6.r.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto wl6s6.r.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto wl6s6.r.rw0
state wl6s6.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto wl6s6.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto wl6s6.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto wl6s6.r.home
state wl6s6.r.home:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto pc5
state cons7.h.c.cwb:
  [* 1 * * *] -> write [* _ * * *], move [S L S S S], goto cons7.h.c.cwb
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto cons7.h.c.cwh
state cons7.h.c.cwh:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto cons7.h.s.sk0
state cons7.h.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto cons7.h.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto cons7.h.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto cons7.h.s.sk1
state cons7.h.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto cons7.h.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto cons7.h.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto cons7.h.s.sk2
state cons7.h.s.sk2:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto cons7.h.s.sk2
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto cons7.h.s.sk2
  [# * * * *] -> write [* * * * *], move [R S S S S], goto cons7.h.s.sk3
state cons7.h.s.sk3:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto cons7.h.s.sk3
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto cons7.h.s.sk3
  [# * * * *] -> write [* * * * *], move [R S S S S], goto cons7.h.s.sk4
state cons7.h.s.sk4:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto cons7.h.s.sk4
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto cons7.h.s.sk4
  [# * * * *] -> write [* * * * *], move [R S S S S], goto cons7.h.s.sk5
state cons7.h.s.sk5:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto cons7.h.cp
state cons7.h.cp:
  [1 * * * *] -> write [* 1 * * *], move [R R S S S], goto cons7.h.cp
  [_ * * * *] -> write [* * * * *], move [S S S S S], goto cons7.h.rin
  [# * * * *] -> write [* * * * *], move [S S S S S], goto cons7.h.rin
state cons7.h.rin:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto cons7.h.rin
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto cons7.h.rin
  [# * * * *] -> write [* * * * *], move [L S S S S], goto cons7.h.r.rw4
state cons7.h.r.rw4:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto cons7.h.r.rw4
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto cons7.h.r.rw4
  [# * * * *] -> write [* * * * *], move [L S S S S], goto cons7.h.r.rw3
state cons7.h.r.rw3:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto cons7.h.r.rw3
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto cons7.h.r.rw3
  [# * * * *] -> write [* * * * *], move [L S S S S], goto cons7.h.r.rw2
state cons7.h.r.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto cons7.h.r.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto cons7.h.r.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto cons7.h.r.rw1
state cons7.h.r.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto cons7.h.r.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto cons7.h.r.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto cons7.h.r.rw0
state cons7.h.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto cons7.h.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto cons7.h.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto cons7.h.r.home
state cons7.h.r.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto cons7.h.w.wk
state cons7.h.w.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto cons7.h.w.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto cons7.h.w.wkh
state cons7.h.w.wkh:
  [* * * * *] -> write [* * * @ *], move [S S S R S], goto cons7.oc.cp
state cons7.oc.cp:
  [* 1 * * *] -> write [* * * 1 *], move [S R S R S], goto cons7.oc.cp
  [* _ * * *] -> write [* * * # *], move [S S S R S], goto cons7.oc.term
state cons7.oc.term:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto cons7.oc.wk
state cons7.oc.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto cons7.oc.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto cons7.oc.wkh
state cons7.oc.wkh:
  [* 1 * * *] -> write [* * * * *], move [S R S S S], goto cons7.oc.wkh
  [* _ * * *] -> write [* * * * *], move [S L S S S], goto cons7.t.c.cwb
state cons7.t.c.cwb:
  [* 1 * * *] -> write [* _ * * *], move [S L S S S], goto cons7.t.c.cwb
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto cons7.t.c.cwh
state cons7.t.c.cwh:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto cons7.t.s.sk0
state cons7.t.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto cons7.t.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto cons7.t.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto cons7.t.s.sk1
state cons7.t.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto cons7.t.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto cons7.t.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto cons7.t.s.sk2
state cons7.t.s.sk2:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto cons7.t.s.sk2
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto cons7.t.s.sk2
  [# * * * *] -> write [* * * * *], move [R S S S S], goto cons7.t.s.sk3
state cons7.t.s.sk3:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto cons7.t.s.sk3
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto cons7.t.s.sk3
  [# * * * *] -> write [* * * * *], move [R S S S S], goto cons7.t.s.sk4
state cons7.t.s.sk4:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto cons7.t.s.sk4
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto cons7.t.s.sk4
  [# * * * *] -> write [* * * * *], move [R S S S S], goto cons7.t.s.sk5
state cons7.t.s.sk5:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto cons7.t.s.sk5
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto cons7.t.s.sk5
  [# * * * *] -> write [* * * * *], move [R S S S S], goto cons7.t.s.sk6
state cons7.t.s.sk6:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto cons7.t.cp
state cons7.t.cp:
  [1 * * * *] -> write [* 1 * * *], move [R R S S S], goto cons7.t.cp
  [_ * * * *] -> write [* * * * *], move [S S S S S], goto cons7.t.rin
  [# * * * *] -> write [* * * * *], move [S S S S S], goto cons7.t.rin
state cons7.t.rin:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto cons7.t.rin
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto cons7.t.rin
  [# * * * *] -> write [* * * * *], move [L S S S S], goto cons7.t.r.rw5
state cons7.t.r.rw5:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto cons7.t.r.rw5
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto cons7.t.r.rw5
  [# * * * *] -> write [* * * * *], move [L S S S S], goto cons7.t.r.rw4
state cons7.t.r.rw4:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto cons7.t.r.rw4
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto cons7.t.r.rw4
  [# * * * *] -> write [* * * * *], move [L S S S S], goto cons7.t.r.rw3
state cons7.t.r.rw3:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto cons7.t.r.rw3
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto cons7.t.r.rw3
  [# * * * *] -> write [* * * * *], move [L S S S S], goto cons7.t.r.rw2
state cons7.t.r.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto cons7.t.r.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto cons7.t.r.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto cons7.t.r.rw1
state cons7.t.r.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto cons7.t.r.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto cons7.t.r.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto cons7.t.r.rw0
state cons7.t.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto cons7.t.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto cons7.t.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto cons7.t.r.home
state cons7.t.r.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto cons7.t.w.wk
state cons7.t.w.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto cons7.t.w.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto cons7.t.w.wkh
state cons7.t.w.wkh:
  [* 1 * * *] -> write [* * * 1 *], move [S R S R S], goto cons7.t.w.wkh
  [* _ * * *] -> write [* * * * *], move [S S S S S], goto cons7.aw.term
state cons7.aw.term:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto cons7.aw.wk
state cons7.aw.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto cons7.aw.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto cons7.aw.wkh
state cons7.aw.wkh:
  [* 1 * * *] -> write [* * * * *], move [S R S S S], goto cons7.aw.wkh
  [* _ * * *] -> write [* * * * *], move [S L S S S], goto cons7.cc.cl.cwb
state cons7.cc.cl.cwb:
  [* 1 * * *] -> write [* _ * * *], move [S L S S S], goto cons7.cc.cl.cwb
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto cons7.cc.cl.cwh
state cons7.cc.cl.cwh:
  [* * * _ *] -> write [* * * * *], move [S S S L S], goto cons7.cc.sl
state cons7.cc.sl:
  [* * * @ *] -> write [* 1 * * *], move [S R S L S], goto cons7.cc.sl
  [* * * 1 *] -> write [* * * * *], move [S S S L S], goto cons7.cc.sl
  [* * * # *] -> write [* * * * *], move [S S S L S], goto cons7.cc.sl
  [* * * _ *] -> write [* * * * *], move [S S S S S], goto cons7.cc.ct
state cons7.cc.ct:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto cons7.cc.w.wk
state cons7.cc.w.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto cons7.cc.w.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto cons7.cc.w.wkh
state cons7.cc.w.wkh:
  [* * * * *] -> write [* * * * *], move [S S S R S], goto cons7.cc.sr
state cons7.cc.sr:
  [* * * @ *] -> write [* * * * *], move [S S S R S], goto cons7.cc.sr
  [* * * 1 *] -> write [* * * * *], move [S S S R S], goto cons7.cc.sr
  [* * * # *] -> write [* * * * *], move [S S S R S], goto cons7.cc.sr
  [* * * _ *] -> write [* * * * *], move [S S S S S], goto cons7.cc.top
state cons7.cc.top:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto cons7.wr.s.sk0
state cons7.wr.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto cons7.wr.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto cons7.wr.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto cons7.wr.s.sk1
state cons7.wr.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto cons7.wr.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto cons7.wr.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto cons7.wr.s.sk2
state cons7.wr.s.sk2:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto cons7.wr.s.sk2
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto cons7.wr.s.sk2
  [# * * * *] -> write [* * * * *], move [R S S S S], goto cons7.wr.s.sk3
state cons7.wr.s.sk3:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto cons7.wr.s.sk3
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto cons7.wr.s.sk3
  [# * * * *] -> write [* * * * *], move [R S S S S], goto cons7.wr.s.sk4
state cons7.wr.s.sk4:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto cons7.wr.bl
state cons7.wr.bl:
  [1 * * * *] -> write [_ * * * *], move [R S S S S], goto cons7.wr.bl
  [_ * * * *] -> write [_ * * * *], move [R S S S S], goto cons7.wr.bl
  [# * * * *] -> write [* * * * *], move [L S S S S], goto cons7.wr.bk
state cons7.wr.bk:
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto cons7.wr.bk
  [# * * * *] -> write [* * * * *], move [R S S S S], goto cons7.wr.st
state cons7.wr.st:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto cons7.wr.wr
state cons7.wr.wr:
  [# * * * *] -> write [* * * * *], move [S S S S S], goto overflow
  [_ 1 * * *] -> write [1 * * * *], move [R R S S S], goto cons7.wr.wr
  [* _ * * *] -> write [* * * * *], move [S S S S S], goto cons7.wr.rin
state cons7.wr.rin:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto cons7.wr.rin
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto cons7.wr.rin
  [# * * * *] -> write [* * * * *], move [L S S S S], goto cons7.wr.r.rw3
state cons7.wr.r.rw3:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto cons7.wr.r.rw3
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto cons7.wr.r.rw3
  [# * * * *] -> write [* * * * *], move [L S S S S], goto cons7.wr.r.rw2
state cons7.wr.r.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto cons7.wr.r.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto cons7.wr.r.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto cons7.wr.r.rw1
state cons7.wr.r.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto cons7.wr.r.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto cons7.wr.r.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto cons7.wr.r.rw0
state cons7.wr.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto cons7.wr.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto cons7.wr.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto cons7.wr.r.home
state cons7.wr.r.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto cons7.wr.w.wk
state cons7.wr.w.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto cons7.wr.w.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto cons7.wr.w.wkh
state cons7.wr.w.wkh:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto pc6
state cons8.h.c.cwb:
  [* 1 * * *] -> write [* _ * * *], move [S L S S S], goto cons8.h.c.cwb
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto cons8.h.c.cwh
state cons8.h.c.cwh:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto cons8.h.s.sk0
state cons8.h.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto cons8.h.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto cons8.h.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto cons8.h.s.sk1
state cons8.h.s.sk1:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto cons8.h.cp
state cons8.h.cp:
  [1 * * * *] -> write [* 1 * * *], move [R R S S S], goto cons8.h.cp
  [_ * * * *] -> write [* * * * *], move [S S S S S], goto cons8.h.rin
  [# * * * *] -> write [* * * * *], move [S S S S S], goto cons8.h.rin
state cons8.h.rin:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto cons8.h.rin
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto cons8.h.rin
  [# * * * *] -> write [* * * * *], move [L S S S S], goto cons8.h.r.rw0
state cons8.h.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto cons8.h.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto cons8.h.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto cons8.h.r.home
state cons8.h.r.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto cons8.h.w.wk
state cons8.h.w.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto cons8.h.w.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto cons8.h.w.wkh
state cons8.h.w.wkh:
  [* * * * *] -> write [* * * @ *], move [S S S R S], goto cons8.oc.cp
state cons8.oc.cp:
  [* 1 * * *] -> write [* * * 1 *], move [S R S R S], goto cons8.oc.cp
  [* _ * * *] -> write [* * * # *], move [S S S R S], goto cons8.oc.term
state cons8.oc.term:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto cons8.oc.wk
state cons8.oc.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto cons8.oc.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto cons8.oc.wkh
state cons8.oc.wkh:
  [* 1 * * *] -> write [* * * * *], move [S R S S S], goto cons8.oc.wkh
  [* _ * * *] -> write [* * * * *], move [S L S S S], goto cons8.t.c.cwb
state cons8.t.c.cwb:
  [* 1 * * *] -> write [* _ * * *], move [S L S S S], goto cons8.t.c.cwb
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto cons8.t.c.cwh
state cons8.t.c.cwh:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto cons8.t.s.sk0
state cons8.t.s.sk0:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto cons8.t.s.sk0
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto cons8.t.s.sk0
  [# * * * *] -> write [* * * * *], move [R S S S S], goto cons8.t.s.sk1
state cons8.t.s.sk1:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto cons8.t.s.sk1
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto cons8.t.s.sk1
  [# * * * *] -> write [* * * * *], move [R S S S S], goto cons8.t.s.sk2
state cons8.t.s.sk2:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto cons8.t.s.sk2
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto cons8.t.s.sk2
  [# * * * *] -> write [* * * * *], move [R S S S S], goto cons8.t.s.sk3
state cons8.t.s.sk3:
  [1 * * * *] -> write [* * * * *], move [R S S S S], goto cons8.t.s.sk3
  [_ * * * *] -> write [* * * * *], move [R S S S S], goto cons8.t.s.sk3
  [# * * * *] -> write [* * * * *], move [R S S S S], goto cons8.t.s.sk4
state cons8.t.s.sk4:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto cons8.t.cp
state cons8.t.cp:
  [1 * * * *] -> write [* 1 * * *], move [R R S S S], goto cons8.t.cp
  [_ * * * *] -> write [* * * * *], move [S S S S S], goto cons8.t.rin
  [# * * * *] -> write [* * * * *], move [S S S S S], goto cons8.t.rin
state cons8.t.rin:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto cons8.t.rin
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto cons8.t.rin
  [# * * * *] -> write [* * * * *], move [L S S S S], goto cons8.t.r.rw3
state cons8.t.r.rw3:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto cons8.t.r.rw3
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto cons8.t.r.rw3
  [# * * * *] -> write [* * * * *], move [L S S S S], goto cons8.t.r.rw2
state cons8.t.r.rw2:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto cons8.t.r.rw2
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto cons8.t.r.rw2
  [# * * * *] -> write [* * * * *], move [L S S S S], goto cons8.t.r.rw1
state cons8.t.r.rw1:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto cons8.t.r.rw1
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto cons8.t.r.rw1
  [# * * * *] -> write [* * * * *], move [L S S S S], goto cons8.t.r.rw0
state cons8.t.r.rw0:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto cons8.t.r.rw0
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto cons8.t.r.rw0
  [# * * * *] -> write [* * * * *], move [S S S S S], goto cons8.t.r.home
state cons8.t.r.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto cons8.t.w.wk
state cons8.t.w.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto cons8.t.w.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto cons8.t.w.wkh
state cons8.t.w.wkh:
  [* 1 * * *] -> write [* * * 1 *], move [S R S R S], goto cons8.t.w.wkh
  [* _ * * *] -> write [* * * * *], move [S S S S S], goto cons8.aw.term
state cons8.aw.term:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto cons8.aw.wk
state cons8.aw.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto cons8.aw.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto cons8.aw.wkh
state cons8.aw.wkh:
  [* 1 * * *] -> write [* * * * *], move [S R S S S], goto cons8.aw.wkh
  [* _ * * *] -> write [* * * * *], move [S L S S S], goto cons8.cc.cl.cwb
state cons8.cc.cl.cwb:
  [* 1 * * *] -> write [* _ * * *], move [S L S S S], goto cons8.cc.cl.cwb
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto cons8.cc.cl.cwh
state cons8.cc.cl.cwh:
  [* * * _ *] -> write [* * * * *], move [S S S L S], goto cons8.cc.sl
state cons8.cc.sl:
  [* * * @ *] -> write [* 1 * * *], move [S R S L S], goto cons8.cc.sl
  [* * * 1 *] -> write [* * * * *], move [S S S L S], goto cons8.cc.sl
  [* * * # *] -> write [* * * * *], move [S S S L S], goto cons8.cc.sl
  [* * * _ *] -> write [* * * * *], move [S S S S S], goto cons8.cc.ct
state cons8.cc.ct:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto cons8.cc.w.wk
state cons8.cc.w.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto cons8.cc.w.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto cons8.cc.w.wkh
state cons8.cc.w.wkh:
  [* * * * *] -> write [* * * * *], move [S S S R S], goto cons8.cc.sr
state cons8.cc.sr:
  [* * * @ *] -> write [* * * * *], move [S S S R S], goto cons8.cc.sr
  [* * * 1 *] -> write [* * * * *], move [S S S R S], goto cons8.cc.sr
  [* * * # *] -> write [* * * * *], move [S S S R S], goto cons8.cc.sr
  [* * * _ *] -> write [* * * * *], move [S S S S S], goto cons8.cc.top
state cons8.cc.top:
  [# * * * *] -> write [* * * * *], move [R S S S S], goto cons8.wr.s.sk0
state cons8.wr.s.sk0:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto cons8.wr.bl
state cons8.wr.bl:
  [1 * * * *] -> write [_ * * * *], move [R S S S S], goto cons8.wr.bl
  [_ * * * *] -> write [_ * * * *], move [R S S S S], goto cons8.wr.bl
  [# * * * *] -> write [* * * * *], move [L S S S S], goto cons8.wr.bk
state cons8.wr.bk:
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto cons8.wr.bk
  [# * * * *] -> write [* * * * *], move [R S S S S], goto cons8.wr.st
state cons8.wr.st:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto cons8.wr.wr
state cons8.wr.wr:
  [# * * * *] -> write [* * * * *], move [S S S S S], goto overflow
  [_ 1 * * *] -> write [1 * * * *], move [R R S S S], goto cons8.wr.wr
  [* _ * * *] -> write [* * * * *], move [S S S S S], goto cons8.wr.rin
state cons8.wr.rin:
  [1 * * * *] -> write [* * * * *], move [L S S S S], goto cons8.wr.rin
  [_ * * * *] -> write [* * * * *], move [L S S S S], goto cons8.wr.rin
  [# * * * *] -> write [* * * * *], move [S S S S S], goto cons8.wr.r.home
state cons8.wr.r.home:
  [* * * * *] -> write [* * * * *], move [S L S S S], goto cons8.wr.w.wk
state cons8.wr.w.wk:
  [* 1 * * *] -> write [* * * * *], move [S L S S S], goto cons8.wr.w.wk
  [* _ * * *] -> write [* * * * *], move [S R S S S], goto cons8.wr.w.wkh
state cons8.wr.w.wkh:
  [* * * * *] -> write [* * * * *], move [S S S S S], goto pc7
