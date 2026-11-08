<?xml version='1.0' encoding='UTF-8'?>
<core:CityModel xmlns:brid="http://www.opengis.net/citygml/bridge/2.0" xmlns:tran="http://www.opengis.net/citygml/transportation/2.0" xmlns:frn="http://www.opengis.net/citygml/cityfurniture/2.0" xmlns:wtr="http://www.opengis.net/citygml/waterbody/2.0" xmlns:sch="http://www.ascc.net/xml/schematron" xmlns:veg="http://www.opengis.net/citygml/vegetation/2.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:tun="http://www.opengis.net/citygml/tunnel/2.0" xmlns:tex="http://www.opengis.net/citygml/texturedsurface/2.0" xmlns:gml="http://www.opengis.net/gml" xmlns:app="http://www.opengis.net/citygml/appearance/2.0" xmlns:gen="http://www.opengis.net/citygml/generics/2.0" xmlns:dem="http://www.opengis.net/citygml/relief/2.0" xmlns:luse="http://www.opengis.net/citygml/landuse/2.0" xmlns:uro="https://www.geospatial.jp/iur/uro/3.1" xmlns:xAL="urn:oasis:names:tc:ciq:xsdschema:xAL:2.0" xmlns:bldg="http://www.opengis.net/citygml/building/2.0" xmlns:smil20="http://www.w3.org/2001/SMIL20/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:smil20lang="http://www.w3.org/2001/SMIL20/Language" xmlns:pbase="http://www.opengis.net/citygml/profiles/base/2.0" xmlns:core="http://www.opengis.net/citygml/2.0" xmlns:grp="http://www.opengis.net/citygml/cityobjectgroup/2.0" xsi:schemaLocation="https://www.geospatial.jp/iur/uro/3.1 ../../schemas/iur/uro/3.1/urbanObject.xsd http://www.opengis.net/citygml/2.0 http://schemas.opengis.net/citygml/2.0/cityGMLBase.xsd http://www.opengis.net/citygml/landuse/2.0 http://schemas.opengis.net/citygml/landuse/2.0/landUse.xsd http://www.opengis.net/citygml/building/2.0 http://schemas.opengis.net/citygml/building/2.0/building.xsd http://www.opengis.net/citygml/transportation/2.0 http://schemas.opengis.net/citygml/transportation/2.0/transportation.xsd http://www.opengis.net/citygml/generics/2.0 http://schemas.opengis.net/citygml/generics/2.0/generics.xsd http://www.opengis.net/citygml/cityobjectgroup/2.0 http://schemas.opengis.net/citygml/cityobjectgroup/2.0/cityObjectGroup.xsd http://www.opengis.net/gml http://schemas.opengis.net/gml/3.1.1/base/gml.xsd">
	<gml:boundedBy>
		<gml:Envelope srsName="http://www.opengis.net/def/crs/EPSG/0/6697" srsDimension="3">
			<gml:lowerCorner>37.42498457047485 138.75203957003438 0</gml:lowerCorner>
			<gml:upperCorner>37.43447622462485 138.76279312935665 0</gml:upperCorner>
		</gml:Envelope>
	</gml:boundedBy>
	<core:cityObjectMember>
		<tran:Road gml:id="tran_250f67a5-54ad-4c20-873d-2e78a307de84">
			<core:creationDate>2023-03-22</core:creationDate>
			<tran:class codeSpace="../../codelists/TransportationComplex_class.xml">1040</tran:class>
			<tran:function codeSpace="../../codelists/Road_function.xml">9020</tran:function>
			<tran:usage codeSpace="../../codelists/Road_usage.xml">9</tran:usage>
			<tran:lod1MultiSurface>
				<gml:MultiSurface>
					<gml:surfaceMember>
						<gml:Polygon>
							<gml:exterior>
								<gml:LinearRing>
									<gml:posList>37.42604994714901 138.7551968390259 0 37.42607621387788 138.755134445074 0 37.42598228572439 138.7550662198354 0 37.42581557270289 138.75494486908988 0 37.425528225063964 138.7547289906007 0 37.42548773502558 138.75470128424183 0 37.42546915898529 138.75468318610223 0 37.42544323417039 138.7547367248382 0 37.42545788871974 138.75475225502987 0 37.4255014254379 138.75478787979253 0 37.42578859299406 138.75500364482926 0 37.42595521633348 138.75512476937845 0 37.42602809118381 138.7551778967652 0 37.42604625947449 138.75519366280903 0 37.42604994714901 138.7551968390259 0</gml:posList>
								</gml:LinearRing>
							</gml:exterior>
						</gml:Polygon>
					</gml:surfaceMember>
				</gml:MultiSurface>
			</tran:lod1MultiSurface>
			<uro:tranDataQualityAttribute>
				<uro:DataQualityAttribute>
					<uro:geometrySrcDescLod1 codeSpace="../../codelists/DataQualityAttribute_geometrySrcDesc.xml">000</uro:geometrySrcDescLod1>
					<uro:thematicSrcDesc codeSpace="../../codelists/DataQualityAttribute_thematicSrcDesc.xml">023</uro:thematicSrcDesc>
					<uro:thematicSrcDesc codeSpace="../../codelists/DataQualityAttribute_thematicSrcDesc.xml">201</uro:thematicSrcDesc>
					<uro:publicSurveyDataQualityAttribute>
						<uro:PublicSurveyDataQualityAttribute>
							<uro:srcScaleLod1 codeSpace="../../codelists/PublicSurveyDataQualityAttribute_srcScale.xml">1</uro:srcScaleLod1>
							<uro:publicSurveySrcDescLod1 codeSpace="../../codelists/PublicSurveyDataQualityAttribute_publicSurveySrcDesc.xml">003</uro:publicSurveySrcDescLod1>
							<uro:publicSurveySrcDescLod1 codeSpace="../../codelists/PublicSurveyDataQualityAttribute_publicSurveySrcDesc.xml">023</uro:publicSurveySrcDescLod1>
						</uro:PublicSurveyDataQualityAttribute>
					</uro:publicSurveyDataQualityAttribute>
				</uro:DataQualityAttribute>
			</uro:tranDataQualityAttribute>
			<uro:roadStructureAttribute>
				<uro:RoadStructureAttribute>
					<uro:widthType codeSpace="../../codelists/RoadStructureAttribute_widthType.xml">9</uro:widthType>
					<uro:width uom="m">-9999</uro:width>
					<uro:sectionType codeSpace="../../codelists/RoadStructureAttribute_sectionType.xml">1</uro:sectionType>
				</uro:RoadStructureAttribute>
			</uro:roadStructureAttribute>
		</tran:Road>
	</core:cityObjectMember><core:cityObjectMember>
		<tran:Road gml:id="tran_606d0d01-8dcd-45a6-b722-f18c3a332070">
			<core:creationDate>2023-03-22</core:creationDate>
			<tran:class codeSpace="../../codelists/TransportationComplex_class.xml">1040</tran:class>
			<tran:function codeSpace="../../codelists/Road_function.xml">3</tran:function>
			<tran:usage codeSpace="../../codelists/Road_usage.xml">9</tran:usage>
			<tran:lod1MultiSurface>
				<gml:MultiSurface>
					<gml:surfaceMember>
						<gml:Polygon>
							<gml:exterior>
								<gml:LinearRing>
									<gml:posList>37.426277550087384 138.7554129698125 0 37.42627892971422 138.7554108683722 0 37.42604994714901 138.7551968390259 0 37.42595824197297 138.75535109693976 0 37.4258941033699 138.7554669200137 0 37.42586169483204 138.75553584505812 0 37.42579424342865 138.7556834053172 0 37.42575591992892 138.75577897655728 0 37.4257079637506 138.7559119142067 0 37.425678020036045 138.7560076278714 0 37.42563469080158 138.75616758416288 0 37.42559847316488 138.75633073045523 0 37.42556981423963 138.7564986456359 0 37.42555005828362 138.7566747285148 0 37.425525152273174 138.75698140616396 0 37.425514933131275 138.75720542741843 0 37.42550811035092 138.75727647383445 0 37.425505987657985 138.75729951622088 0 37.42548024072414 138.75757783162976 0 37.42545202172128 138.75787376455855 0 37.42542262388781 138.7581727439013 0 37.42539457991113 138.7584703718028 0 37.42536500405795 138.75876765637352 0 37.42533807531025 138.7590491303482 0 37.42531204798533 138.7593301541461 0 37.425285216197715 138.75960789944398 0 37.42525967386056 138.75987265536713 0 37.42523285721006 138.76014294311517 0 37.425208021114024 138.7604138024686 0 37.425182007239464 138.76068725628184 0 37.425146874533326 138.7610500517087 0 37.425134533780195 138.76117045397703 0 37.42510452547743 138.76149722364062 0 37.42507168858037 138.76183946365214 0 37.42502644575683 138.7622899012353 0 37.42499135657548 138.76267145013014 0 37.42498457047485 138.76274519269174 0 37.425247540676615 138.76279312935665 0 37.42525988983427 138.76271023925537 0 37.4252947949155 138.76233049505518 0 37.42534003739708 138.76188028186544 0 37.42537296701995 138.76153691335085 0 37.42540288233216 138.7612114969442 0 37.42541513076988 138.7610921119576 0 37.4254504473193 138.76072773292725 0 37.42547646353041 138.76045326126476 0 37.425501297727386 138.76018330598907 0 37.42552802237781 138.75991391975137 0 37.42555356605056 138.75964859795997 0 37.42558048977894 138.75937006221304 0 37.42560651745387 138.75908892217925 0 37.42563335322058 138.7588088027586 0 37.42566292967148 138.7585112922984 0 37.42566708047215 138.75846746807682 0 37.425670309659274 138.7584330176169 0 37.42569106460164 138.75821332582674 0 37.42572037193991 138.75791456997058 0 37.42574868361723 138.75761750756072 0 37.42577655285841 138.75731637355153 0 37.425783373450486 138.75724634377826 0 37.42580531407692 138.75701908511985 0 37.4258333561234 138.7567206641137 0 37.425851364013404 138.75656118513234 0 37.425876098312635 138.75641630459813 0 37.42590776672913 138.7562733684172 0 37.425946372697325 138.75613079471617 0 37.42597132571583 138.75605110935857 0 37.42601375232352 138.75593340719035 0 37.42604591522264 138.7558531801538 0 37.42610874923453 138.75571577402633 0 37.42613482111101 138.75566027190024 0 37.426190275403854 138.7555601246479 0 37.426277550087384 138.7554129698125 0</gml:posList>
								</gml:LinearRing>
							</gml:exterior>
						</gml:Polygon>
					</gml:surfaceMember>
				</gml:MultiSurface>
			</tran:lod1MultiSurface>
			<uro:tranDataQualityAttribute>
				<uro:DataQualityAttribute>
					<uro:geometrySrcDescLod1 codeSpace="../../codelists/DataQualityAttribute_geometrySrcDesc.xml">000</uro:geometrySrcDescLod1>
					<uro:thematicSrcDesc codeSpace="../../codelists/DataQualityAttribute_thematicSrcDesc.xml">023</uro:thematicSrcDesc>
					<uro:thematicSrcDesc codeSpace="../../codelists/DataQualityAttribute_thematicSrcDesc.xml">201</uro:thematicSrcDesc>
					<uro:publicSurveyDataQualityAttribute>
						<uro:PublicSurveyDataQualityAttribute>
							<uro:srcScaleLod1 codeSpace="../../codelists/PublicSurveyDataQualityAttribute_srcScale.xml">1</uro:srcScaleLod1>
							<uro:publicSurveySrcDescLod1 codeSpace="../../codelists/PublicSurveyDataQualityAttribute_publicSurveySrcDesc.xml">003</uro:publicSurveySrcDescLod1>
							<uro:publicSurveySrcDescLod1 codeSpace="../../codelists/PublicSurveyDataQualityAttribute_publicSurveySrcDesc.xml">023</uro:publicSurveySrcDescLod1>
						</uro:PublicSurveyDataQualityAttribute>
					</uro:publicSurveyDataQualityAttribute>
				</uro:DataQualityAttribute>
			</uro:tranDataQualityAttribute>
			<uro:roadStructureAttribute>
				<uro:RoadStructureAttribute>
					<uro:widthType codeSpace="../../codelists/RoadStructureAttribute_widthType.xml">9</uro:widthType>
					<uro:width uom="m">-9999</uro:width>
					<uro:sectionType codeSpace="../../codelists/RoadStructureAttribute_sectionType.xml">1</uro:sectionType>
				</uro:RoadStructureAttribute>
			</uro:roadStructureAttribute>
		</tran:Road>
	</core:cityObjectMember></core:CityModel>