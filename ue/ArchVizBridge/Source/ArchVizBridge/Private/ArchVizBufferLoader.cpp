// SPDX-License-Identifier: MIT
// Path C (spec 12.1): the mesh components hold the GLB's own triangles.
// Nothing is derived from profiles or parameters. Collision is not made from
// these meshes (12.1).

#include "ArchVizAssets.h"
#include "ArchVizLoadCommon.h"
#include "ArchVizModel.h"
#include "ArchVizRuntime.h"
#include "Components/StaticMeshComponent.h"
#include "Engine/StaticMesh.h"
#include "GameFramework/Actor.h"
#include "ProceduralMeshComponent.h"

namespace ArchViz
{
	namespace
	{
		/** Section `Section`: `Part`'s triangles with a vertex per corner, so faces shade flat. */
		void FillSection(UProceduralMeshComponent& Component, int32 Section, const FMesh& Mesh, const FMeshPart& Part)
		{
			TArray<FVector> Positions, Normals;
			TArray<int32> Triangles;
			for (int32 I = Part.First; I + 2 < Part.First + Part.Num; I += 3)
			{
				const FVector A = Mesh.Positions[Mesh.Indices[I]];
				const FVector B = Mesh.Positions[Mesh.Indices[I + 1]];
				const FVector C = Mesh.Positions[Mesh.Indices[I + 2]];
				// UE's front faces have the right-hand normal pointing inward.
				const FVector Normal = -FVector::CrossProduct(B - A, C - A).GetSafeNormal();
				for (const FVector& Corner : { A, B, C })
				{
					Triangles.Add(Positions.Add(Corner));
					Normals.Add(Normal);
				}
			}
			Component.CreateMeshSection_LinearColor(Section, Positions, Triangles, Normals,
				TArray<FVector2D>(), TArray<FLinearColor>(), TArray<FProcMeshTangent>(), false);
		}

		/**
		 * A wall's mesh names its faces and gets a section for each part, so
		 * each takes its own material (T-584); any other mesh is one section.
		 * A section takes its face's material, else the first slot by name.
		 * False when the master material is missing.
		 */
		bool FillMesh(UProceduralMeshComponent& Component, const FElement& Element, const FMesh& Mesh,
			FLoadResult& Out)
		{
			TArray<FString> Slots;
			Element.MaterialSlots.GetKeys(Slots);
			Slots.Sort();
			const FString First = Slots.IsEmpty() ? FString() : Element.MaterialSlots[Slots[0]];
			if (!Mesh.Parts.ContainsByPredicate([](const FMeshPart& Part) { return !Part.Face.IsEmpty(); }))
			{
				FillSection(Component, 0, Mesh, FMeshPart{ FString(), 0, Mesh.Indices.Num() });
				return Out.Materials->Apply(Component, First);
			}
			TArray<FString>& Faces = Out.Faces.Add(Element.Id);
			for (const FMeshPart& Part : Mesh.Parts)
			{
				const int32 Section = Faces.Add(Part.Face);
				FillSection(Component, Section, Mesh, Part);
				const FString* Id = Element.MaterialSlots.Find(Part.Face);
				if (!Out.Materials->ApplySection(Component, Section, Id ? *Id : First))
				{
					return false;
				}
			}
			return true;
		}

		/**
		 * Shows each section whose slot the element gives a material in that
		 * material (T-557).
		 */
		void ApplySlots(UStaticMeshComponent& Component, const FElement& Element, const FModelSet::FEntry& Entry,
			const FMaterialSet& Materials)
		{
			for (int32 S = 0; S < Entry.Model.Sections.Num(); ++S)
			{
				if (const FString* Id =
						Element.MaterialSlots.Find(Entry.Model.Materials[Entry.Model.Sections[S].Material].Name))
				{
					Materials.ApplyToModel(Component, S, *Id);
				}
			}
		}

		/**
		 * The slot names of a model file that are glass for any of its elements,
		 * sorted. Glass casts no shadow, so sun and sky light come through; the
		 * file's users share its mesh, and name the same slots.
		 */
		TArray<FString> GlassSlots(const FScene& Scene, const FString& File, const FMaterialSet& Materials)
		{
			TArray<FString> Out;
			for (const FElement& Element : Scene.Elements)
			{
				if (Element.Rotation >= 0 && Element.Mesh == File)
				{
					for (const TPair<FString, FString>& Slot : Element.MaterialSlots)
					{
						if (Materials.IsGlass(Slot.Value))
						{
							Out.AddUnique(Slot.Key);
						}
					}
				}
			}
			Out.Sort();
			return Out;
		}

		/** A model file's element: a static mesh component sharing the file's mesh, turned in quarter turns. */
		void PlaceModel(AActor& Actor, const FElement& Element, const FModelSet& Models, FLoadResult& Out)
		{
			UStaticMeshComponent* Component = NewObject<UStaticMeshComponent>(&Actor);
			Attach(Actor, *Component, Element.Translation);
			// Counterclockwise from above in the document; UE's yaw turns the other way.
			Component->SetWorldRotation(FRotator(0, -90.0 * Element.Rotation, 0));
			// The footprints in scene.json are the collision (spec 12.1).
			Component->SetCollisionEnabled(ECollisionEnabled::NoCollision);
			const FModelSet::FEntry& Entry = *Models.Find(Element.Mesh);
			FModelSet::Show(*Component, Entry);
			ApplySlots(*Component, Element, Entry, *Out.Materials);
			Out.Elements.Add(Element.Id, Component);
		}

		/**
		 * The steps of a load: scene.json; the element meshes, one a step; the
		 * materials' textures, one a step, and the materials; the model files, one a step; the elements, one a step; and
		 * what takes them all.
		 */
		class FBufferLoad final : public ISceneLoad
		{
		public:
			FBufferLoad(const FString& InPackageDir, AActor& InOwner, FLoadResult& InOut,
				TSharedPtr<const FAssetSet> InBefore)
				: PackageDir(InPackageDir), Owner(InOwner), Out(InOut), Before(MoveTemp(InBefore))
			{
			}

			virtual bool Step(FString& Error) override
			{
				const bool bDid = DoStep(Error);
				// Also where the step did without the file, as for a material's
				// texture: the package is not what its manifest says (T-642).
				if (Out.Assets && !Out.Assets->Damage().IsEmpty())
				{
					Error = Out.Assets->Damage();
					return false;
				}
				return bDid;
			}

			virtual bool Done() const override { return Next == EStage::Done; }

		private:
			bool DoStep(FString& Error)
			{
				switch (Next)
				{
				case EStage::Scene:
					return ReadSceneFile(Error);
				case EStage::Meshes:
					return ReadMesh(Error);
				case EStage::Materials:
					// The slow part: the screen is drawn between the files.
					if (TextureAt < Textures.Num())
					{
						// One that cannot be read is named by the materials.
						const TPair<FString, bool>& Texture = Textures[TextureAt++];
						FString Why;
						Out.Assets->Texture(Texture.Key, Texture.Value, Why);
						return true;
					}
					Out.Materials = FMaterialSet::Load(Scene, *Out.Assets);
					Models = MakeShared<FModelSet>();
					Next = Files.IsEmpty() ? EStage::Elements : EStage::Models;
					At = 0;
					return true;
				case EStage::Models:
					return ReadModel(Error);
				case EStage::Elements:
					return PlaceElement(Error);
				case EStage::Finish:
					return Finish(Error);
				default:
					return true;
				}
			}

		public:
			virtual FLoadProgress Progress() const override
			{
				switch (Next)
				{
				case EStage::Models:
					return { ELoadStep::Models, At, Files.Num() };
				case EStage::Elements:
					return { ELoadStep::Building, At, Count };
				case EStage::Finish:
				case EStage::Done:
					return { ELoadStep::Building, Count, Count };
				default:
					return {};
				}
			}

			virtual const FString& ProjectName() const override { return Name; }

		private:
			enum class EStage : uint8
			{
				Scene,
				Meshes,
				Materials,
				Models,
				Elements,
				Finish,
				Done,
			};

			bool ReadSceneFile(FString& Error)
			{
				// The manifest is read before the files it names.
				Out.Assets = MakeShared<FAssetSet>(PackageDir, MoveTemp(Before));
				if (!Out.Assets->HasManifest())
				{
					Error = TEXT("manifest.sha256 is missing");
					return false;
				}
				TArray<uint8> Bytes;
				const bool bRead =
					Out.Assets->ReadFile(TEXT("scene.json"), Bytes, Error) && ReadSceneBytes(Bytes, Scene, Error);
				Name = Scene.ProjectName;
				if (!bRead)
				{
					return false;
				}
				Count = Scene.Elements.Num();
				Meshes.SetNum(Count);
				Files = FModelSet::Files(Scene);
				Textures = FMaterialSet::Textures(Scene);
				Next = EStage::Meshes;
				return true;
			}

			/** Every mesh is read first, so a bad package makes no components. */
			bool ReadMesh(FString& Error)
			{
				if (At >= Count)
				{
					Next = EStage::Materials;
					return true;
				}
				const int32 I = At++;
				const FString& File = Scene.Elements[I].Mesh;
				// A model file is read whole by the model set.
				if (File.IsEmpty() || Scene.Elements[I].Rotation >= 0)
				{
					return true;
				}
				Meshes[I] = Out.Assets->Mesh(File, Error);
				return Meshes[I].IsValid();
			}

			bool ReadModel(FString& Error)
			{
				if (!Models->Add(Files[At], *Out.Assets, GlassSlots(Scene, Files[At], *Out.Materials), Error))
				{
					return false;
				}
				if (++At >= Files.Num())
				{
					Next = EStage::Elements;
					At = 0;
				}
				return true;
			}

			bool PlaceElement(FString& Error)
			{
				if (At == 0)
				{
					Out.Models = Models;
					PlaceFiducials(Owner, Scene, Out);
				}
				if (At >= Count)
				{
					Next = EStage::Finish;
					return true;
				}
				const int32 I = At++;
				const FElement& Element = Scene.Elements[I];
				AActor* Actor = SpawnElementActor(Owner, Element);
				Out.Actors.Add(Element.Id, Actor);
				if (Element.Door)
				{
					PlaceDoor(*Actor, Element, Out);
				}
				if (Element.Mesh.IsEmpty())
				{
					return true;
				}
				if (Element.Rotation >= 0)
				{
					PlaceModel(*Actor, Element, *Out.Models, Out);
					return true;
				}
				UProceduralMeshComponent* Component = NewObject<UProceduralMeshComponent>(Actor);
				Attach(*Actor, *Component, Element.Translation);
				Out.Elements.Add(Element.Id, Component);
				if (!FillMesh(*Component, Element, *Meshes[I], Out))
				{
					Error = TEXT("the master material is missing from this build");
					return false;
				}
				return true;
			}

			/** The profile of each light that has a readable one, by light id. */
			TMap<FString, UTextureLightProfile*> ReadProfiles()
			{
				TMap<FString, UTextureLightProfile*> Profiles;
				for (FLight& Light : Scene.Lights)
				{
					if (Light.Ies.IsEmpty())
					{
						continue;
					}
					// One that cannot be read leaves the light as it is and
					// stays on the list as not applied.
					FString Why;
					if (UTextureLightProfile* Profile = Out.Assets->Profile(Light.Ies, Why))
					{
						Profiles.Add(Light.Id, Profile);
						Light.bIesApplied = true;
					}
					else
					{
						UE_LOG(LogTemp, Warning, TEXT("ArchViz: %s not applied: %s"), *Light.Ies, *Why);
					}
				}
				return Profiles;
			}

			bool Finish(FString& Error)
			{
				AddCollision(Owner, Scene, Out.Solids, Out.Actors);
				AddLights(Owner, Scene, Out.Lights, Out.Actors, ReadProfiles());
				StopFixtureShadows(Scene, Out.Elements);
				ApplyTilts(Scene, Out);
				if (!MakeGlows(Scene, *Out.Models, Out.Elements, Out.Glows))
				{
					Error = TEXT("the emissive material is missing from this build");
					return false;
				}
				Out.ProposedLines = ProposedLines(Scene);
				Out.ProposedLines.Append(Out.Materials->Notes());
				for (const FProposedLine& Line : Out.ProposedLines)
				{
					Out.Proposed.Add(ProposedText(Line));
				}
				Out.Scene = MoveTemp(Scene);
				Out.Assets->Finish(Out.Models);
				Next = EStage::Done;
				return true;
			}

			const FString PackageDir;
			AActor& Owner;
			FLoadResult& Out;
			TSharedPtr<const FAssetSet> Before;
			EStage Next = EStage::Scene;
			FScene Scene;
			FString Name;
			TArray<TSharedPtr<const FMesh>> Meshes;
			TArray<FString> Files;
			TSharedPtr<FModelSet> Models;
			TArray<TPair<FString, bool>> Textures;
			int32 TextureAt = 0;
			/** The element or file of the stage that comes next. */
			int32 At = 0;
			int32 Count = 0;
		};

		class FBufferLoader final : public ISceneLoader
		{
		public:
			virtual TUniquePtr<ISceneLoad> Begin(const FString& PackageDir, AActor& Owner, FLoadResult& Out,
				TSharedPtr<const FAssetSet> Before) override
			{
				return MakeUnique<FBufferLoad>(PackageDir, Owner, Out, MoveTemp(Before));
			}
		};
	}

	TUniquePtr<ISceneLoader> MakeBufferLoader()
	{
		return MakeUnique<FBufferLoader>();
	}
}
